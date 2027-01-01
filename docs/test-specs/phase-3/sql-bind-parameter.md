# SQLBindParameter, SQLNumParams, SQLDescribeParam (Phase 3)

## Reference

- SQLBindParameter:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17
- SQLBindCol:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17
- SQLGetDescField:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescfield-function?view=sql-server-ver17
- SQLGetDescRec:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescrec-function?view=sql-server-ver17
- SQLSetDescField:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17
- SQLExecute:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecute-function?view=sql-server-ver17
- Converting Data from SQL to C Data Types:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-sql-to-c-data-types?view=sql-server-ver17
- SQLNumParams:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnumparams-function?view=sql-server-ver17
- SQLDescribeParam:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribeparam-function?view=sql-server-ver17
- Converting Data from C to SQL Data Types:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-c-to-sql-data-types?view=sql-server-ver17
- C to SQL: Character:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-character?view=sql-server-ver17
- C to SQL: Numeric:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-numeric?view=sql-server-ver17
- C to SQL: Binary:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-binary?view=sql-server-ver17
- C to SQL: Date:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-date?view=sql-server-ver17
- C to SQL: Time:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-time?view=sql-server-ver17
- C to SQL: Timestamp:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-timestamp?view=sql-server-ver17
- C to SQL: GUID:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-guid?view=sql-server-ver17
- C to SQL: Year-Month Intervals:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-year-month-intervals?view=sql-server-ver17
- C to SQL: Day-Time Intervals:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-day-time-intervals?view=sql-server-ver17
- SQL to C: Year-Month Intervals:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-year-month-intervals?view=sql-server-ver17
- SQL to C: Day-Time Intervals:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-day-time-intervals?view=sql-server-ver17
- Numeric Literal Syntax:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/numeric-literal-syntax?view=sql-server-ver17
- Rules for Conversions:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/rules-for-conversions?view=sql-server-ver17
- Date, Time, and Timestamp Escape Sequences:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/date-time-and-timestamp-escape-sequences?view=sql-server-ver17
- C to SQL Data Conversion Examples:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-data-conversion-examples?view=sql-server-ver17
- C Data Types:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17
- SQL Data Types:
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-data-types?view=sql-server-ver17
- SQLSetStmtAttr:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17
- SQLGetDiagField:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagfield-function?view=sql-server-ver17
- SQLMoreResults:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlmoreresults-function?view=sql-server-ver17
- Using Arrays of Parameters:
  https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/using-arrays-of-parameters?view=sql-server-ver17

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### SQLBindParameter — Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLBindParameter — SQLSTATE

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07006 | Restricted data type attribute violation | The data type identified by the *ValueType* argument cannot be converted to the data type identified by the *ParameterType* argument. Notice that this error may be returned by **SQLExecDirect**, **SQLExecute**, or **SQLPutData** at execution time, instead of by **SQLBindParameter**. |
| 07009 | Invalid descriptor index | (DM) The value specified for the argument *ParameterNumber* was less than 1. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the \**MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY003 | Invalid application buffer type | The value specified by the argument *ValueType* was not a valid C data type or SQL_C_DEFAULT. |
| HY004 | Invalid SQL data type | The value specified for the argument *ParameterType* was neither a valid ODBC SQL data type identifier nor a driver-specific SQL data type identifier supported by the driver. |
| HY009 | Invalid argument value | (DM) The argument *ParameterValuePtr* was a null pointer, the argument *StrLen_or_IndPtr* was a null pointer, and the argument *InputOutputType* was not SQL_PARAM_OUTPUT. (DM) SQL_PARAM_OUTPUT, where the argument *ParameterValuePtr* was a null pointer, the C type was char or binary, and the BufferLength (*cbValueMax*) was greater than 0. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. ... |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY021 | Inconsistent descriptor information | The descriptor information checked during a consistency check was not consistent. (See the "Consistency Checks" section in **SQLSetDescField**.) The value specified for the argument *DecimalDigits* was outside the range of values supported by the data source for a column of the SQL data type specified by the *ParameterType* argument. |
| HY090 | Invalid string or buffer length | (DM) The value in *BufferLength* was less than 0. (See the description of the SQL_DESC_DATA_PTR field in **SQLSetDescField**.) |
| HY104 | Invalid precision or scale value | The value specified for the argument *ColumnSize* or *DecimalDigits* was outside the range of values supported by the data source for a column of the SQL data type specified by the *ParameterType* argument. |
| HY105 | Invalid parameter type | (DM) The value specified for the argument *InputOutputType* was invalid. (See "Comments.") |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the value specified for the argument *ValueType* and the driver-specific value specified for the argument *ParameterType*. ... |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. ... |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

### SQLBindParameter — argument rules

- "If *ParameterNumber* in the call to **SQLBindParameter** is greater than the value of SQL_DESC_COUNT, **SQLSetDescField** is called to increase the value of SQL_DESC_COUNT to *ParameterNumber*."
- *InputOutputType* is one of `SQL_PARAM_INPUT`, `SQL_PARAM_INPUT_OUTPUT`, `SQL_PARAM_OUTPUT`, `SQL_PARAM_INPUT_OUTPUT_STREAM`, or `SQL_PARAM_OUTPUT_STREAM`. "Except in calls to procedures, all parameters in SQL statements are input parameters."
- *ValueType* "sets the SQL_DESC_TYPE, SQL_DESC_CONCISE_TYPE, and SQL_DESC_DATETIME_INTERVAL_CODE fields of the APD" and must be one of the C data types.
- *ParameterType* "must be one of the values listed in the SQL Data Types section of Appendix D ... This argument sets the SQL_DESC_TYPE, SQL_DESC_CONCISE_TYPE, and SQL_DESC_DATETIME_INTERVAL_CODE fields of the IPD."
- "An application calls **SQLBindParameter** to bind each parameter marker in a SQL statement. Bindings remain in effect until the application calls **SQLBindParameter** again, calls **SQLFreeStmt** with the SQL_RESET_PARAMS option, or calls **SQLSetDescField** to set the SQL_DESC_COUNT header field of the APD to 0."

### SQLBindParameter — descriptor mapping and failed-bind rule

Verbatim from the "Arguments" and "Descriptors" sections.

- *ParameterNumber* [Input] "Parameter number, ordered sequentially in
  increasing parameter order, starting at 1."
- "Calls **SQLGetDescField** to get the APD's SQL_DESC_COUNT field, and if the
  value of the *ColumnNumber* argument exceeds the value of SQL_DESC_COUNT,
  calls **SQLSetDescField** to increase the value of SQL_DESC_COUNT to
  *ColumnNumber*." (step 2; step 5 repeats the rule for the IPD)
- "If the call to **SQLBindParameter** fails, the content of the descriptor
  fields that it would have set in the APD are undefined, and the
  SQL_DESC_COUNT field of the APD is unchanged. In addition, the
  SQL_DESC_LENGTH, SQL_DESC_PRECISION, SQL_DESC_SCALE, and SQL_DESC_TYPE fields
  of the appropriate record in the IPD are undefined and the SQL_DESC_COUNT
  field of the IPD is unchanged."

### SQLBindParameter — ValueType datetime and interval rules

Verbatim from the "*ValueType* Argument" section.

- "If the *ValueType* argument is one of the interval data types, the
  SQL_DESC_TYPE field of the *ParameterNumber* record of the APD is set to
  SQL_INTERVAL, the SQL_DESC_CONCISE_TYPE field of the APD is set to the concise
  interval data type, and the SQL_DESC_DATETIME_INTERVAL_CODE field of the
  *ParameterNumber* record is set to a subcode for the specific interval data
  type. ... The default interval leading precision (2) and default interval
  seconds precision (6), as set in the SQL_DESC_DATETIME_INTERVAL_PRECISION and
  SQL_DESC_PRECISION fields of the APD, respectively, are used for the data. ..."
- "If the *ValueType* argument is one of the datetime data types, the
  SQL_DESC_TYPE field of the *ParameterNumber* record of the APD is set to
  SQL_DATETIME, the SQL_DESC_CONCISE_TYPE field of the *ParameterNumber* record
  of the APD is set to the concise datetime C data type, and the
  SQL_DESC_DATETIME_INTERVAL_CODE field of the *ParameterNumber* record is set to
  a subcode for the specific datetime data type. (See [Appendix D: Data
  Types](../appendixes/appendix-d-data-types).)"

### SQLBindParameter — InputOutputType values and combinations

Verbatim from the "InputOutputType Argument" section (values abbreviated to their
names; the streaming notes are full).

- `SQL_PARAM_INPUT`: "When the statement is executed, the driver sends data for
  the parameter to the data source; the \**ParameterValuePtr* buffer must contain
  a valid input value, or the \**StrLen_or_IndPtr* buffer must contain
  SQL_NULL_DATA, SQL_DATA_AT_EXEC, or the result of the SQL_LEN_DATA_AT_EXEC
  macro."
- `SQL_PARAM_INPUT_OUTPUT`: "When the statement is executed, the driver sends
  data for the parameter to the data source; ... After the statement is
  executed, the driver returns data for the parameter to the application; if the
  data source does not return a value for an input/output parameter, the driver
  sets the \**StrLen_or_IndPtr* buffer to SQL_NULL_DATA."
- `SQL_PARAM_OUTPUT`: "After the statement is executed, the driver returns data
  for the parameter to the application, unless the *ParameterValuePtr* and
  \**StrLen_or_IndPtr* arguments are both null pointers, in which case the driver
  discards the output value."
- `SQL_PARAM_INPUT_OUTPUT_STREAM`: "Indicates that an input/output parameter
  should be streamed. **SQLGetData** can read parameter values in parts.
  *BufferLength* is ignored because the buffer length will be determined at the
  call of **SQLGetData**. The value of the \**StrLen_or_IndPtr* buffer must
  contain SQL_NULL_DATA, SQL_DEFAULT_PARAM, SQL_DATA_AT_EXEC, or the result of
  the SQL_LEN_DATA_AT_EXEC macro. A parameter must be bound as a
  data-at-execution (DAE) parameter at input if it will be streamed at output."
- `SQL_PARAM_OUTPUT_STREAM`: "Same as SQL_PARAM_INPUT_OUTPUT_STREAM, for an
  output parameter. \**StrLen_or_IndPtr* is ignored at input."

Verbatim combination table:

| *InputOutputType* | \**StrLen_or_IndPtr* | Outcome | Remark on ParameterValuePtr |
| --- | --- | --- | --- |
| SQL_PARAM_INPUT | SQL_LEN_DATA_AT_EXEC(*len*) or SQL_DATA_AT_EXEC | Input in parts | *ParameterValuePtr* can be any pointer value that will be returned by **SQLParamData** as the user-defined token whose value was passed with *ParameterValuePtr*. |
| SQL_PARAM_INPUT | Not SQL_LEN_DATA_AT_EXEC(*len*) or SQL_DATA_AT_EXEC | Input bound buffer | *ParameterValuePtr* is the address of the input buffer. |
| SQL_PARAM_OUTPUT | Ignored at input. | Output bound buffer | *ParameterValuePtr* is the address of the output buffer. |
| SQL_PARAM_OUTPUT_STREAM | Ignored at input. | Streamed output | *ParameterValuePtr* can be any pointer value, which will be returned by **SQLParamData** as the user-defined token whose value was passed with *ParameterValuePtr*. |
| SQL_PARAM_INPUT_OUTPUT | SQL_LEN_DATA_AT_EXEC(*len*) or SQL_DATA_AT_EXEC | Input in parts and output bound buffer | *ParameterValuePtr* is the address of the output buffer, which will also be returned by **SQLParamData** as the user-defined token whose value was passed with *ParameterValuePtr*. |
| SQL_PARAM_INPUT_OUTPUT | Not SQL_LEN_DATA_AT_EXEC(*len*) or SQL_DATA_AT_EXEC | Input bound buffer and output bound buffer | *ParameterValuePtr* is the address of the shared input/output buffer. |
| SQL_PARAM_INPUT_OUTPUT_STREAM | SQL_LEN_DATA_AT_EXEC(*len*) or SQL_DATA_AT_EXEC | Input in parts and streamed output | *ParameterValuePtr* can be any non-null pointer value, which will be returned by **SQLParamData** as the user-defined token whose value was passed with *ParameterValuePtr* for both input and output. |

"The driver must decide which SQL types are allowed when an application binds an
output or input-output parameter as streamed. The driver manager will not
generate an error for an invalid SQL type."

### SQLBindParameter — StrLen_or_IndPtr and ParameterValuePtr null-pointer rules

- "An application can set the *ParameterValuePtr* argument to a null pointer, as
  long as *\*StrLen_or_IndPtr* is SQL_NULL_DATA or SQL_DATA_AT_EXEC. (This
  applies only to input or input/output parameters.)"
- "If *StrLen_or_IndPtr* is a null pointer, the driver assumes that all input
  parameter values are non-NULL and that character and binary data is
  null-terminated. If *InputOutputType* is SQL_PARAM_OUTPUT or
  SQL_PARAM_OUTPUT_STREAM and *ParameterValuePtr* and *StrLen_or_IndPtr* are both
  null pointers, the driver discards the output value."

### SQLBindParameter — ParameterValuePtr and BufferLength output rules

Verbatim from the "ParameterValuePtr Argument" and "BufferLength Argument"
sections.

- "If the *InputOutputType* argument is SQL\_PARAM\_INPUT\_OUTPUT or
  SQL\_PARAM\_OUTPUT, *ParameterValuePtr* points to a buffer in which the driver
  returns the output value. If the procedure returns one or more result sets,
  the \**ParameterValuePtr* buffer is not guaranteed to be set until all result
  sets/row counts have been processed. If the buffer is not set until processing
  is complete, the output parameters and return values are unavailable until
  **SQLMoreResults** returns SQL\_NO\_DATA. Calling **SQLCloseCursor** or
  **SQLFreeStmt** with an Option of SQL\_CLOSE will cause these values to be
  discarded."
- "For input/output and output parameters, [*BufferLength*] is used to determine
  whether to truncate character and binary C data on output:
  - For character C data, if the number of bytes available to return is greater
    than or equal to *BufferLength*, the data in \**ParameterValuePtr* is
    truncated to *BufferLength* less the length of a null-termination character
    and is null-terminated by the driver.
  - For binary C data, if the number of bytes available to return is greater
    than *BufferLength*, the data in \**ParameterValuePtr* is truncated to
    *BufferLength* bytes."

### SQLExecute — Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NEED\_DATA,
SQL\_STILL\_EXECUTING, SQL\_ERROR, SQL\_NO\_DATA, SQL\_INVALID\_HANDLE, or
SQL\_PARAM\_DATA\_AVAILABLE.

### SQLExecute — SQLSTATE

Verbatim. "The return code associated with each SQLSTATE value is SQL\_ERROR,
unless noted otherwise."

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01001 | Cursor operation conflict | The prepared statement associated with the *StatementHandle* contained a positioned update or delete statement, and no rows or more than one row were updated or deleted. (For more information about updates to more than one row, see the description of the SQL\_ATTR\_SIMULATE\_CURSOR *Attribute* in **SQLSetStmtAttr**.) (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01003 | NULL value eliminated in set function | The prepared statement associated with *StatementHandle* contained a set function (such as **AVG**, **MAX**, **MIN**, and so on), but not the **COUNT** set function, and NULL argument values were eliminated before the function was applied. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | String or binary data returned for an output parameter resulted in the truncation of nonblank character or non-NULL binary data. If it was a string value, it was right-truncated. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01006 | Privilege not revoked | The prepared statement associated with the *StatementHandle* was a **REVOKE** statement, and the user did not have the specified privilege. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01007 | Privilege not granted | The prepared statement associated with the *StatementHandle* was a **GRANT** statement, and the user could not be granted the specified privilege. |
| 01S02 | Option value changed | A specified statement attribute was invalid because of implementation working conditions, so a similar value was temporarily substituted. (**SQLGetStmtAttr** can be called to determine what the temporarily substituted value is.) The substitute value is valid for the *StatementHandle* until the cursor is closed, at which point the statement attribute reverts to its previous value. The statement attributes that can be changed are: SQL\_ATTR\_CONCURRENCY, SQL\_ATTR\_CURSOR\_TYPE, SQL\_ATTR\_KEYSET\_SIZE, SQL\_ATTR\_MAX\_LENGTH, SQL\_ATTR\_MAX\_ROWS, SQL\_ATTR\_QUERY\_TIMEOUT, and SQL\_ATTR\_SIMULATE\_CURSOR. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S07 | Fractional truncation | The data returned for an input/output or output parameter was truncated such that the fractional part of a numeric data type was truncated or the fractional portion of the time component of a time, timestamp, or interval data type was truncated. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07002 | COUNT field incorrect | The number of parameters specified in **SQLBindParameter** was less than the number of parameters in the SQL statement contained in \**StatementText*.**SQLBindParameter** was called with *ParameterValuePtr* set to a null pointer, *StrLen\_or\_IndPtr* not set to SQL\_NULL\_DATA or SQL\_DATA\_AT\_EXEC, and *InputOutputType* not set to SQL\_PARAM\_OUTPUT, so that the number of parameters specified in **SQLBindParameter** was greater than the number of parameters in the SQL statement contained in \**StatementText*. |
| 07006 | Restricted data type attribute violation | The data value identified by the *ValueType* argument in **SQLBindParameter** for the bound parameter could not be converted to the data type identified by the *ParameterType* argument in **SQLBindParameter**. The data value returned for a parameter bound as SQL\_PARAM\_INPUT\_OUTPUT or SQL\_PARAM\_OUTPUT could not be converted to the data type identified by the *ValueType* argument in **SQLBindParameter**. (If the data values for one or more rows could not be converted but one or more rows were successfully returned, this function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07007 | Restricted parameter value violation | The parameter type SQL\_PARAM\_INPUT\_OUTPUT\_STREAM is only used for a parameter that sends and receives data in parts. An input bound buffer is not allowed for this parameter type. This error will occur when the parameter type is SQL\_PARAM\_INPUT\_OUTPUT, and when the \**StrLen\_or\_IndPtr* specified in **SQLBindParameter** is not equal to SQL\_NULL\_DATA, SQL\_DEFAULT\_PARAM, SQL\_LEN\_DATA\_AT\_EXEC(len), or SQL\_DATA\_AT\_EXEC. |
| 07S01 | Invalid use of default parameter | A parameter value, set with **SQLBindParameter**, was SQL\_DEFAULT\_PARAM, and the corresponding parameter was not a parameter for an ODBC canonical procedure invocation. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 21S02 | Degree of derived table does not match column list | The prepared statement associated with the *StatementHandle* contained a **CREATE VIEW** statement, and the unqualified column list (the number of columns specified for the view in the *column-identifier* arguments of the SQL statement) contained more names than the number of columns in the derived table defined by the *query-specification* argument of the SQL statement. |
| 22001 | String data, right truncation | The assignment of a character or binary value to a column resulted in the truncation of nonblank (character) or non-null (binary) characters or bytes. |
| 22002 | Indicator variable required but not supplied | NULL data was bound to an output parameter whose *StrLen\_or\_IndPtr* set by **SQLBindParameter** was a null pointer. |
| 22003 | Numeric value out of range | The prepared statement associated with the *StatementHandle* contained a bound numeric parameter, and the parameter value caused the whole (as opposed to fractional) part of the number to be truncated when assigned to the associated table column. Returning a numeric value (as numeric or string) for one or more input/output or output parameters would have caused the whole (as opposed to fractional) part of the number to be truncated. |
| 22007 | Invalid datetime format | The prepared statement associated with the *StatementHandle* contained a SQL statement that contained a date, time, or timestamp structure as a bound parameter, and the parameter was, respectively, an invalid date, time, or timestamp. An input/output or output parameter was bound to a date, time, or timestamp C structure, and a value in the returned parameter was, respectively, an invalid date, time, or timestamp. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 22008 | Datetime field overflow | The prepared statement associated with the *StatementHandle* contained a datetime expression that, when computed, resulted in a date, time, or timestamp structure that was invalid. A datetime expression computed for an input/output or output parameter resulted in a date, time, or timestamp C structure that was invalid. |
| 22012 | Division by zero | The prepared statement associated with the *StatementHandle* contained an arithmetic expression that caused division by zero. An arithmetic expression calculated for an input/output or output parameter resulted in division by zero. |
| 22015 | Interval field overflow | \**StatementText* contained an exact numeric or interval parameter that, when converted to an interval SQL data type, caused a loss of significant digits.\**StatementText* contained an interval parameter with more than one field that, when converted to a numeric data type in a column, had no representation in the numeric data type.\**StatementText* contained parameter data that was assigned to an interval SQL type, and there was no representation of the value of the C type in the interval SQL type. Assigning an input/output or output parameter that was an exact numeric or interval SQL type to an interval C type caused a loss of significant digits. When an input/output or output parameter was assigned to an interval C structure, there was no representation of the data in the interval data structure. |
| 22018 | Invalid character value for cast specification | \**StatementText* contained a C type that was an exact or approximate numeric, a datetime, or an interval data type; the SQL type of the column was a character data type; and the value in the column was not a valid literal of the bound C type. When an input/output or output parameter was returned, the SQL type was an exact or approximate numeric, a datetime, or an interval data type; the C type was SQL\_C\_CHAR; and the value in the column was not a valid literal of the bound SQL type. |
| 22019 | Invalid escape character | The prepared statement associated with *StatementHandle* contained a **LIKE** predicate with an **ESCAPE** in the **WHERE** clause, and the length of the escape character following **ESCAPE** was not equal to 1. |
| 22025 | Invalid escape sequence | The prepared statement associated with *StatementHandle* contained "**LIKE***pattern value***ESCAPE***escape character*" in the **WHERE** clause, and the character following the escape character in the pattern value was not one of "%" or "\_". |
| 23000 | Integrity constraint violation | The prepared statement associated with the *StatementHandle* contained a parameter. The parameter value was NULL for a column defined as NOT NULL in the associated table column, a duplicate value was supplied for a column constrained to contain only unique values, or some other integrity constraint was violated. |
| 24000 | Invalid cursor state | A cursor was positioned on the *StatementHandle* by **SQLFetch** or **SQLFetchScroll**. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL\_NO\_DATA, and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL\_NO\_DATA. A cursor was open on the *StatementHandle*. The prepared statement associated with the *StatementHandle* contained a positioned update or delete statement, and the cursor was positioned before the start of the result set or after the end of the result set. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| 42000 | Syntax error or access violation | The user did not have permission to execute the prepared statement associated with the *StatementHandle*. |
| 44000 | WITH CHECK OPTION violation | The prepared statement associated with *StatementHandle* contained an **INSERT** statement performed on a viewed table or a table derived from the viewed table that was created by specifying **WITH CHECK OPTION**, such that one or more rows affected by the **INSERT** statement will no longer be present in the viewed table. The prepared statement associated with *StatementHandle* contained an **UPDATE** statement performed on a viewed table or a table derived from the viewed table that was created by specifying **WITH CHECK OPTION**, such that one or more rows affected by the **UPDATE** statement will no longer be present in the viewed table. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLExecute** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) The *StatementHandle* was not prepared. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | A parameter value, set with **SQLBindParameter**, was a null pointer, and the parameter length value was not 0, SQL\_NULL\_DATA, SQL\_DATA\_AT\_EXEC, SQL\_DEFAULT\_PARAM, or less than or equal to SQL\_LEN\_DATA\_AT\_EXEC\_OFFSET. A parameter value, set with **SQLBindParameter**, was not a null pointer; the C data type was SQL\_C\_BINARY or SQL\_C\_CHAR; and the parameter length value was less than 0 but was not SQL\_NTS, SQL\_NULL\_DATA, SQL\_DEFAULT\_PARAM, or SQL\_DATA\_AT\_EXEC, or less than or equal to SQL\_LEN\_DATA\_AT\_EXEC\_OFFSET. A parameter length value bound by **SQLBindParameter** was set to SQL\_DATA\_AT\_EXEC; the SQL type was either SQL\_LONGVARCHAR, SQL\_LONGVARBINARY, or a long data source-specific data type; and the SQL\_NEED\_LONG\_DATA\_LEN information type in **SQLGetInfo** was "Y". |
| HY105 | Invalid parameter type | The value specified for the argument *InputOutputType* in **SQLBindParameter** was SQL\_PARAM\_OUTPUT, and the parameter was an input parameter. |
| HY109 | Invalid cursor position | The prepared statement was a positioned update or delete statement, and the cursor was positioned (by **SQLSetPos** or **SQLFetchScroll**) on a row that had been deleted or could not be fetched. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The combination of the current settings of the SQL\_ATTR\_CONCURRENCY and SQL\_ATTR\_CURSOR\_TYPE statement attributes was not supported by the driver or data source. The SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_VARIABLE, and the SQL\_ATTR\_CURSOR\_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Converting Data from SQL to C Data Types — output-conversion contract

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-sql-to-c-data-types?view=sql-server-ver17.

"The tables in the following sections describe how the driver or data source
converts data retrieved from the data source; drivers are required to support
conversions to all ODBC C data types from the ODBC SQL data types that they
support. For a given ODBC SQL data type, the first column of the table lists the
legal input values of the *TargetType* argument in `SQLBindCol` and `SQLGetData`.
The second column lists the outcomes of a test, often using the *BufferLength*
argument specified in `SQLBindCol` or `SQLGetData`, which the driver performs to
determine whether it can convert the data. For each outcome, the third and
fourth columns list the values placed in the buffers specified by the
*TargetValuePtr* and *StrLen\_or\_IndPtr* arguments specified in `SQLBindCol` or
`SQLGetData` after the driver has attempted to convert the data. (The
*StrLen\_or\_IndPtr* argument corresponds to the `SQL_DESC_OCTET_LENGTH_PTR`
field of the ARD.) The last column lists the SQLSTATE returned for each outcome
by `SQLFetch`, `SQLFetchScroll`, or `SQLGetData`."

"If the *TargetType* argument in `SQLBindCol` or `SQLGetData` contains an
identifier for an ODBC C data type not shown in the table for a given ODBC SQL
data type, `SQLFetch`, `SQLFetchScroll`, or `SQLGetData` returns SQLSTATE 07006
(Restricted data type attribute violation). If the *TargetType* argument
contains an identifier that specifies a conversion from a driver-specific SQL
data type to an ODBC C data type and this conversion isn't supported by the
driver, `SQLFetch`, `SQLFetchScroll`, or `SQLGetData` returns SQLSTATE HYC00
(Optional feature not implemented)."

"Although it's not shown in the tables, the driver returns `SQL_NULL_DATA` in the
buffer specified by the *StrLen\_or\_IndPtr* argument when the SQL data value is
`NULL`. ... When SQL data is converted to character C data, the character count
returned in *StrLen\_or\_IndPtr* doesn't include the null-termination byte."

"**Byte length of data** is the number of bytes of C data available to return in
*TargetValuePtr*, whether or not the data is truncated before it's returned to
the application. For string data, this doesn't include the space for the
null-termination character."

### SQLNumParams — Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLNumParams — SQLSTATE

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. ... |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. ... |
| HY010 | Function sequence error | (DM) The function was called prior to calling **SQLPrepare** or **SQLExecDirect** for the *StatementHandle*. ... |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) ... |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. ... |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | ... |

### SQLNumParams — argument rules

- "**SQLNumParams** can be called only after **SQLPrepare** has been called."
- "If the statement associated with *StatementHandle* does not contain parameters, **SQLNumParams** sets \**ParameterCountPtr* to 0."
- "The number of parameters returned by **SQLNumParams** is the same value as the SQL_DESC_COUNT field of the IPD."

### SQLDescribeParam — Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLDescribeParam — SQLSTATE

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07009 | Invalid descriptor index | (DM) The value specified for the argument *ParameterNumber* is less than 1. The value specified for the argument *ParameterNumber* was greater than the number of parameters in the associated SQL statement. The parameter marker was part of a non-DML statement. The parameter marker was part of a **SELECT** list. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 21S01 | Insert value list does not match column list | The number of parameters in the **INSERT** statement did not match the number of columns in the table named in the statement. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. ... |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. ... |
| HY010 | Function sequence error | (DM) The function was called before calling **SQLPrepare** or **SQLExecDirect** for the *StatementHandle*. ... |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) ... |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. ... |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | ... |

### SQLDescribeParam — argument rules

- *ParameterNumber* is "ordered sequentially in increasing parameter order, starting at 1."
- *DataTypePtr* "is read from the SQL_DESC_CONCISE_TYPE record field of the IPD."
- *ParameterSizePtr* returns "the size, in characters, of the column or expression of the corresponding parameter marker as defined by the data source."
- *NullablePtr* "is read from the SQL_DESC_NULLABLE field of the IPD": `SQL_NO_NULLS` (default), `SQL_NULLABLE`, or `SQL_NULLABLE_UNKNOWN`.

### SQLBindParameter — ColumnSize and DecimalDigits argument rules

Verbatim from the "ColumnSize Argument" and "DecimalDigits Argument" sections;
a rule of "ignored" means the argument is not validated against that SQL type.

- "If *ParameterType* is SQL_CHAR, SQL_VARCHAR, SQL_LONGVARCHAR, SQL_BINARY,
  SQL_VARBINARY, SQL_LONGVARBINARY, or one of the concise SQL datetime or
  interval data types, the SQL_DESC_LENGTH field of the IPD is set to the value
  of *ColumnSize*."
- "If *ParameterType* is SQL_DECIMAL, SQL_NUMERIC, SQL_FLOAT, SQL_REAL, or
  SQL_DOUBLE, the SQL_DESC_PRECISION field of the IPD is set to the value of
  *ColumnSize*."
- "For other data types, the *ColumnSize* argument is ignored."
- "If *ParameterType* is SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP, SQL_INTERVAL_SECOND,
  SQL_INTERVAL_DAY_TO_SECOND, SQL_INTERVAL_HOUR_TO_SECOND, or
  SQL_INTERVAL_MINUTE_TO_SECOND, the SQL_DESC_PRECISION field of the IPD is set
  to *DecimalDigits*. If *ParameterType* is SQL_NUMERIC or SQL_DECIMAL, the
  SQL_DESC_SCALE field of the IPD is set to *DecimalDigits*. For all other data
  types, the *DecimalDigits* argument is ignored."

#### Validation scope

Only the SQL types the mapping bullets above name are validated; for every
other *ParameterType* both arguments are ignored and must not fail the bind.

- *ColumnSize* is validated only where it maps to `SQL_DESC_LENGTH` (the
  character, binary, and concise datetime/interval types) or
  `SQL_DESC_PRECISION` (the exact and approximate numeric types). A mapped
  value that the IPD field cannot represent is `HY104`.
- *DecimalDigits* is validated only where it maps to the precision of
  `SQL_TYPE_TIME` (92), `SQL_TYPE_TIMESTAMP` (93), the ODBC 2.x aliases
  `SQL_TIME` (10) and `SQL_TIMESTAMP` (11), or a seconds-bearing interval type,
  or to the `SQL_NUMERIC`/`SQL_DECIMAL` scale. A mapped value outside the data
  source's range is `HY104`; in particular a negative *DecimalDigits* with a
  2.x time/timestamp *ParameterType* (`SQL_TIME`/`SQL_TIMESTAMP`) is
  `SQL_ERROR`/`HY104`, matching the 3.x `SQL_TYPE_TIME`/`SQL_TYPE_TIMESTAMP`
  rule.
- For an ignored (unmapped) type an unrepresentable *ColumnSize* must not fail
  the bind: the host records a representable placeholder in the APD (the value
  is unused for that type) and returns `SQL_SUCCESS`. An ignored
  *DecimalDigits* is likewise not validated.

`SQL_DECIMAL` with `DecimalDigits = -1` and `SQL_VARCHAR` with a *ColumnSize*
that does not fit `SQLLEN` are the mapped `HY104` cases; `SQL_INTEGER` with
either argument out of range binds `SQL_SUCCESS`.

The host-local tests that pin this rule are the existing harness test
`bind_parameter_argument_rules_match_the_reference` in
`test-harness/tests/statement_bind_parameter.rs`, the inline unit test
`bind_parameter_validates_decimal_digits_only_for_mapped_types` in
`sdk/src/odbc/ffi/statement/mod.rs`, and/or an ABI test in
`sdk/abi-tests/tests/statement_execution.rs`; the coder extends them to cover
`SQL_TIME` (10) and `SQL_TIMESTAMP` (11) with a negative *DecimalDigits*
(`SQL_ERROR`/`HY104`) alongside the 3.x types.

### Converting Data from C to SQL Data Types — input-conversion contract

Verbatim from https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-c-to-sql-data-types?view=sql-server-ver17.

"The tables in the following sections describe how the driver or data source converts data sent to the data source; drivers are required to support conversions from all ODBC C data types to the ODBC SQL data types that they support. For a given ODBC C data type, the first column of the table lists the legal input values of the *ParameterType* argument in **SQLBindParameter**. The second column lists the outcomes of a test that the driver performs to determine if it can convert the data. The third column lists the SQLSTATE returned for each outcome by **SQLExecDirect**, **SQLExecute**, **SQLBulkOperations**, **SQLSetPos**, or **SQLPutData**. Data is sent to the data source only if SQL_SUCCESS is returned."

"If the *ParameterType* argument in **SQLBindParameter** contains the identifier of an ODBC SQL data type that is not shown in the table for a given C data type, **SQLBindParameter** returns SQLSTATE 07006 (Restricted data type attribute violation). If the *ParameterType* argument contains a driver-specific identifier and the driver does not support the conversion from the specific ODBC C data type to that driver-specific SQL data type, **SQLBindParameter** returns SQLSTATE HYC00 (Optional feature not implemented)."

"If the *ParameterValuePtr* and *StrLen_or_IndPtr* arguments specified in **SQLBindParameter** are both null pointers, that function returns SQLSTATE HY009 (Invalid use of null pointer). Although it is not shown in the tables, an application sets the value of the length/indicator buffer pointed to by the *StrLen_or_IndPtr* argument of **SQLBindParameter** or the value of the *StrLen_or_IndPtr* argument of **SQLPutData** to SQL_NULL_DATA to specify a NULL SQL data value. ... The application sets these values to SQL_NTS to specify that the value in \**ParameterValuePtr* in **SQLBindParameter** or \**DataPtr* in **SQLPutData** (pointed to by the SQL_DESC_DATA_PTR field of the APD) is a null-terminated string."

"**Byte length of data** - Number of bytes of SQL data available to send to the data source, whether or not the data will be truncated before it is sent to the data source. For string data, this does not include space for the null-termination character."

### C to SQL: Character — conversion table

Verbatim from https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-character?view=sql-server-ver17.

"The identifiers for the character ODBC C data type are:

SQL_C_CHAR

SQL_C_WCHAR

The following table shows the ODBC SQL data types to which C character data may be converted. ..."

| SQL type identifier | Test | SQLSTATE |
| --- | --- | --- |
| SQL_CHAR SQL_VARCHAR SQL_LONGVARCHAR | Byte length of data <= Column length. Byte length of data > Column length. | n/a 22001 |
| SQL_WCHAR SQL_WVARCHAR SQL_WLONGVARCHAR | Character length of data <= Column length. Character length of data > Column length. | n/a 22001 |
| SQL_DECIMAL SQL_NUMERIC SQL_TINYINT SQL_SMALLINT SQL_INTEGER SQL_BIGINT | Data converted without truncation Data converted with truncation of fractional digits[e] Conversion of data would result in loss of whole (as opposed to fractional) digits[e] Data value is not a *numeric-literal* | n/a 22001 22001 22018 |
| SQL_REAL SQL_FLOAT SQL_DOUBLE | Data is within the range of the data type to which the number is being converted Data is outside the range of the data type to which the number is being converted Data value is not a *numeric-literal* | n/a 22003 22018 |
| SQL_BIT | Data is 0 or 1 Data is greater than 0, less than 2, and not equal to 1 Data is less than 0 or greater than or equal to 2 Data is not a *numeric-literal* | n/a 22001 22003 22018 |
| SQL_BINARY SQL_VARBINARY SQL_LONGVARBINARY | (Byte length of data) / 2 &lt;= column byte length (Byte length of data) / 2 &gt; column byte length Data value is not a hexadecimal value | n/a 22001 22018 |
| SQL_TYPE_DATE | Data value is a valid *ODBC-date-literal* Data value is a valid *ODBC-timestamp-literal*; time portion is zero Data value is a valid *ODBC-timestamp-literal*; time portion is nonzero[a] Data value is not a valid *ODBC-date-literal* or *ODBC-timestamp-literal* | n/a n/a 22008 22018 |
| SQL_TYPE_TIME | Data value is a valid *ODBC-time-literal* Data value is a valid *ODBC-timestamp-literal*; fractional seconds portion is zero[b] Data value is a valid *ODBC-timestamp-literal*; fractional seconds portion is nonzero[b] Data value is not a valid *ODBC-time-literal* or *ODBC-timestamp-literal* | n/a n/a 22008 22018 |
| SQL_TYPE_TIMESTAMP | Data value is a valid *ODBC-timestamp-literal*; fractional seconds portion not truncated Data value is a valid *ODBC-timestamp-literal*; fractional seconds portion truncated Data value is a valid *ODBC-date-literal*[c] Data value is a valid *ODBC-time-literal*[d] Data value is not a valid *ODBC-date-literal*, *ODBC-time-literal*, or *ODBC-timestamp-literal* | n/a 22008 n/a n/a 22018 |
| All SQL interval types | Data value is a valid *interval value*; no truncation occurs Data value is a valid *interval value*; the value in one of the fields is truncated The data value is not a valid interval literal | n/a 22015 22018 |

[a] The time portion of the timestamp is truncated.

[b] The date portion of the timestamp is ignored.

[c] The time portion of the timestamp is set to zero.

[d] The date portion of the timestamp is set to the current date.

[e] The driver/data source effectively waits until the entire string has been received (even if the character data is sent in pieces by calls to **SQLPutData**) before attempting to perform the conversion.

"When character C data is converted to numeric, date, time, or timestamp SQL data, leading and trailing blanks are ignored."

"When character C data is converted to binary SQL data, each two bytes of character data are converted to a single byte (8 bits) of binary data. Each two bytes of character data represent a number in hexadecimal form. For example, "01" is converted to a binary 00000001 and "FF" is converted to a binary 11111111.

The driver always converts pairs of hexadecimal digits to individual bytes and ignores the null-termination byte. Because of this, if the length of the character string is odd, the last byte of the string (excluding the null-termination byte, if any) is not converted."

### Numeric Literal Syntax

Verbatim from https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/numeric-literal-syntax?view=sql-server-ver17.

"The following syntax is used for numeric literals in ODBC:

*numeric-literal* ::= *signed-numeric-literal | unsigned-numeric-literal*

*signed-numeric-literal* ::= [*sign*] *unsigned-numeric-literal*

*unsigned-numeric-literal* ::= *exact-numeric-literal | approximate-numeric-literal*

*exact-numeric-literal* ::= *unsigned-integer* [*period*[*unsigned-integer*]] *|period unsigned-integer*

*sign* ::= *plus-sign | minus-sign*

*approximate-numeric-literal* ::= *mantissa E exponent*

*mantissa* ::= *exact-numeric-literal*

*exponent* ::= *signed-integer*

*signed-integer* ::= [*sign*] *unsigned-integer*

*unsigned-integer* ::= *digit...*

*plus-sign* ::= *+*

*minus-sign* ::= -

*digit* ::= 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 0

*period* ::= ."

### Rules for Conversions — Character Source to Numeric Target

Verbatim from https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/rules-for-conversions?view=sql-server-ver17.

"1. Replace CS with the value obtained by removing any leading or trailing spaces in CS. If CS is not a valid *numeric-literal*, SQLSTATE 22018 (Invalid character value for cast specification) is returned.
2. Replace CS with the value obtained by removing leading zeroes before the decimal point, trailing zeroes after the decimal point, or both.
3. Convert CS to NT. If the conversion results in a loss of significant digits, SQLSTATE 22003 (Numeric value out of range) is returned. If the conversion results in the loss of nonsignificant digits, SQLSTATE 01S07 (Fractional truncation) is returned."

### Date, Time, and Timestamp Escape Sequences

Verbatim from https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/date-time-and-timestamp-escape-sequences?view=sql-server-ver17.

"ODBC defines escape sequences for date, time, and timestamp literals. The syntax of these escape sequences is as follows:

```
{d 'value'}
{t 'value'}
{ts 'value'}
```

In BNF notation, the syntax is as follows:

```bnf
ODBC-date-time-escape ::=
     ODBC-date-escape
     | ODBC-time-escape
     | ODBC-timestamp-escape

ODBC-date-escape ::=
     ODBC-esc-initiator d 'date-value' ODBC-esc-terminator

ODBC-time-escape ::=
     ODBC-esc-initiator t 'time-value' ODBC-esc-terminator

ODBC-timestamp-escape ::=
     ODBC-esc-initiator ts 'timestamp-value' ODBC-esc-terminator

ODBC-esc-initiator ::= {

ODBC-esc-terminator ::= }

date-value ::=
     years-value date-separator months-value date-separator days-value

time-value ::=
     hours-value time-separator minutes-value time-separator seconds-value

timestamp-value ::= date-value timestamp-separator time-value

date-separator ::= -

time-separator ::= :

timestamp-separator ::=
     (The blank character)

years-value ::= digit digit digit digit

months-value ::= digit digit

days-value ::= digit digit

hours-value ::= digit digit

minutes-value ::= digit digit

seconds-value ::= digit digit[.digit...]
```"

The C Data Types page adds, for the datetime structures: "The values of the year, month, day, hour, minute, and second fields in the datetime C data types must conform to the constraints of the Gregorian calendar." The character literal grammar above fixes the digit widths and separators; the calendar constraint is the reference's statement of what makes a date/time/timestamp value valid.

### C to SQL Data Conversion Examples — SQL_C_CHAR to SQL_DECIMAL

Verbatim from https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-data-conversion-examples?view=sql-server-ver17.

| C type identifier | C data value | SQL type identifier | Column length | SQL data value | SQLSTATE |
| --- | --- | --- | --- | --- | --- |
| SQL_C_CHAR | 1234.56\0[a] | SQL_DECIMAL | 8[b] | 1234.56 | n/a |
| SQL_C_CHAR | 1234.56\0[a] | SQL_DECIMAL | 7[b] | 1234.5 | 22001 |
| SQL_C_CHAR | 1234.56\0[a] | SQL_DECIMAL | 4 | ---- | 22003 |

[a] "\0" represents a null-termination byte. The null-termination byte is required only if the length of the data is SQL_NTS.

[b] In addition to bytes for numbers, one byte is required for a sign and another byte is required for the decimal point.

### C to SQL: Numeric — conversion table

Verbatim from https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-numeric?view=sql-server-ver17.

"The identifiers for the numeric ODBC C data types are:

SQL\_C\_STINYINT

SQL\_C\_SLONG

SQL\_C\_UTINYINT

SQL\_C\_ULONG

SQL\_C\_TINYINT

SQL\_C\_LONG

SQL\_C\_SSHORT

SQL\_C\_FLOAT

SQL\_C\_USHORT

SQL\_C\_DOUBLE

SQL\_C\_SHORT

SQL\_C\_NUMERIC

SQL\_C\_SBIGINT

SQL\_C\_UBIGINT

The following table shows the ODBC SQL data types to which numeric C data may be converted. For an explanation of the columns and terms in the table, see [Converting Data from C to SQL Data Types](converting-data-from-c-to-sql-data-types)."

| SQL type identifier | Test | SQLSTATE |
| --- | --- | --- |
| SQL\_CHAR SQL\_VARCHAR SQL\_LONGVARCHAR | Number of digits &lt;= Column byte length Number of digits &gt; Column byte length | n/a 22001 |
| SQL\_WCHAR SQL\_WVARCHAR SQL\_WLONGVARCHAR | Number of characters &lt;= Column character length Number of characters &gt; Column character length | n/a 22001 |
| SQL\_DECIMAL[b] SQL\_NUMERIC[b] SQL\_TINYINT[b] SQL\_SMALLINT[b] SQL\_INTEGER[b] SQL\_BIGINT[b] | Data converted without truncation or with truncated of fractional digits Data converted with truncation of whole digits | n/a 22003 |
| SQL\_REAL SQL\_FLOAT SQL\_DOUBLE | Data is within the range of the data type to which the number is being converted Data is outside the range of the data type to which the number is being converted | n/a 22003 |
| SQL\_BIT | Data is 0 or 1 Data is greater than 0, less than 2, and not equal to 1 Data is less than 0 or greater than or equal to 2 | n/a 22001 22003 |
| SQL\_INTERVAL\_YEAR[a] SQL\_INTERVAL\_MONTH[a] SQL\_INTERVAL\_DAY[a] SQL\_INTERVAL\_HOUR[a] SQL\_INTERVAL\_MINUTE[a] SQL\_INTERVAL\_SECOND[a] | Data not truncated. Data truncated. | n/a 22015 |

[a] These conversions are supported only for the exact numeric data types (SQL\_C\_STINYINT, SQL\_C\_UTINYINT, SQL\_C\_SSHORT, SQL\_C\_USHORT, SQL\_C\_SLONG, SQL\_C\_ULONG, or SQL\_C\_NUMERIC). They are not supported for the approximate numeric data types (SQL\_C\_FLOAT or SQL\_C\_DOUBLE). Exact numeric C data types cannot be converted to an interval SQL type whose interval precision is not a single field.

[b] For the "n/a" case, a driver may optionally return SQL\_SUCCESS\_WITH\_INFO and 01S07 when there is a fractional truncation.

"The driver ignores the length/indicator value when converting data from the numeric C data types and assumes that the size of the data buffer is the size of the numeric C data type. The length/indicator value is passed in the *StrLen\_or\_Ind* argument in **SQLPutData** and in the buffer specified with the *StrLen\_or\_IndPtr* argument in **SQLBindParameter**. The data buffer is specified with the *DataPtr* argument in **SQLPutData** and the *ParameterValuePtr* argument in **SQLBindParameter**."

### C to SQL: Binary — conversion table

Verbatim from https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-binary?view=sql-server-ver17.

"The identifier for the binary ODBC C data type is:

SQL\_C\_BINARY

The following table shows the ODBC SQL data types to which binary C data may be converted. For an explanation of the columns and terms in the table, see [Converting Data from C to SQL Data Types](converting-data-from-c-to-sql-data-types)."

| SQL type identifier | Test | SQLSTATE |
| --- | --- | --- |
| SQL\_CHAR SQL\_VARCHAR SQL\_LONGVARCHAR | Byte length of data &lt;= Column byte length Byte length of data &gt; Column byte length | n/a 22001 |
| SQL\_WCHAR SQL\_WVARCHAR SQL\_WLONGVARCHAR | Character length of data &lt;= Column character length Character length of data &gt; Column character length | n/a 22001 |
| SQL\_DECIMAL SQL\_NUMERIC SQL\_TINYINT SQL\_SMALLINT SQL\_INTEGER SQL\_BIGINT SQL\_REAL SQL\_FLOAT SQL\_DOUBLE SQL\_BIT SQL\_TYPE\_DATE SQL\_TYPE\_TIME SQL\_TYPE\_TIMESTAMP | Byte length of data = SQL data length Byte length of data &lt;&gt; SQL data length | n/a 22003 |
| SQL\_BINARY SQL\_VARBINARY SQL\_LONGVARBINARY | Length of data &lt;= column length Length of data &gt; column length | n/a 22001 |

### C to SQL: Date — conversion table

Verbatim from https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-date?view=sql-server-ver17.

"The identifier for the date ODBC C data type is:

SQL\_C\_TYPE\_DATE

The following table shows the ODBC SQL data types to which date C data may be converted. For an explanation of the columns and terms in the table, see [Converting Data from C to SQL Data Types](converting-data-from-c-to-sql-data-types)."

| SQL type identifier | Test | SQLSTATE |
| --- | --- | --- |
| SQL\_CHAR SQL\_VARCHAR SQL\_LONGVARCHAR | Column byte length &gt;= 10 Column byte length &lt; 10 Data value is not a valid date | n/a 22001 22008 |
| SQL\_WCHAR SQL\_WVARCHAR SQL\_WLONGVARCHAR | Column character length &gt;= 10 Column character length &lt; 10 Data value is not a valid date | n/a 22001 22008 |
| SQL\_TYPE\_DATE | Data value is a valid date Data value is not a valid date | n/a 22007 |
| SQL\_TYPE\_TIMESTAMP | Data value is a valid date[a] Data value is not a valid date | n/a 22007 |

[a] The time portion of the timestamp is set to zero.

"For information about what values are valid in a SQL\_C\_TYPE\_DATE structure, see [C Data Types](c-data-types), earlier in this appendix.

When date C data is converted to character SQL data, the resulting character data is in the "*yyyy*-*mm*-*dd*" format.

The driver ignores the length/indicator value when converting data from the date C data type and assumes that the size of the data buffer is the size of the date C data type. The length/indicator value is passed in the *StrLen\_or\_Ind* argument in **SQLPutData** and in the buffer specified with the *StrLen\_or\_IndPtr* argument in **SQLBindParameter**. The data buffer is specified with the *DataPtr* argument in **SQLPutData** and the *ParameterValuePtr* argument in **SQLBindParameter**."

### C to SQL: Time — conversion table

Verbatim from https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-time?view=sql-server-ver17.

"The identifier for the time ODBC C data type is:

SQL\_C\_TYPE\_TIME

The following table shows the ODBC SQL data types to which time C data may be converted. For an explanation of the columns and terms in the table, see [Converting Data from C to SQL Data Types](converting-data-from-c-to-sql-data-types)."

| SQL type identifier | Test | SQLSTATE |
| --- | --- | --- |
| SQL\_CHAR SQL\_VARCHAR SQL\_LONGVARCHAR | Column byte length &gt;= 8 Column byte length &lt; 8 Data value is not a valid time | n/a 22001 22008 |
| SQL\_WCHAR SQL\_WVARCHAR SQL\_WLONGVARCHAR | Column character length &gt;= 8 Column character length &lt; 8 Data value is not a valid time | n/a 22001 22008 |
| SQL\_TYPE\_TIME | Data value is a valid time Data value is not a valid time | n/a 22007 |
| SQL\_TYPE\_TIMESTAMP | Data value is a valid time[a] Data value is not a valid time | n/a 22007 |

[a] The date portion of the timestamp is set to the current date, and the fractional seconds portion of the timestamp is set to zero.

"For information about what values are valid in a SQL\_C\_TYPE\_TIME structure, see [C Data Types](c-data-types), earlier in this appendix.

When time C data is converted to character SQL data, the resulting character data is in the "*hh*:*mm*:*ss*" format.

The driver ignores the length/indicator value when converting data from the time C data type and assumes that the size of the data buffer is the size of the time C data type. The length/indicator value is passed in the *StrLen\_or\_Ind* argument in **SQLPutData** and in the buffer specified with the *StrLen\_or\_IndPtr* argument in **SQLBindParameter**. The data buffer is specified with the *DataPtr* argument in **SQLPutData** and the *ParameterValuePtr* argument in **SQLBindParameter**."

### C to SQL: Timestamp — conversion table

Verbatim from https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-timestamp?view=sql-server-ver17.

"The identifier for the timestamp ODBC C data type is:

SQL\_C\_TYPE\_TIMESTAMP

The following table shows the ODBC SQL data types to which timestamp C data may be converted. For an explanation of the columns and terms in the table, see [Converting Data from C to SQL Data Types](converting-data-from-c-to-sql-data-types)."

| SQL type identifier | Test | SQLSTATE |
| --- | --- | --- |
| SQL\_CHAR SQL\_VARCHAR SQL\_LONGVARCHAR | Column byte length &gt;= Character byte length 19 &lt;= Column byte length &lt; Character byte length Column byte length &lt; 19 Data value is not a valid timestamp | n/a 22001 22001 22008 |
| SQL\_WCHAR SQL\_WVARCHAR SQL\_WLONGVARCHAR | Column character length &gt;= Character length of data 19 &lt;= Column character length &lt; Character length of data Column character length &lt; 19 Data value is not a valid timestamp | n/a 22001 22001 22008 |
| SQL\_TYPE\_DATE | Time fields are zero Time fields are nonzero Data value does not contain a valid date | n/a 22008 22007 |
| SQL\_TYPE\_TIME | Fractional seconds fields are zero[a] Fractional seconds fields are nonzero[a] Data value does not contain a valid time | n/a 22008 22007 |
| SQL\_TYPE\_TIMESTAMP | Fractional seconds fields are not truncated Fractional seconds fields are truncated Data value is not a valid timestamp | n/a 22008 22007 |

[a] The date fields of the timestamp structure are ignored.

"For information about what values are valid in a SQL\_C\_TIMESTAMP structure, see [C Data Types](c-data-types), earlier in this appendix.

When timestamp C data is converted to character SQL data, the resulting character data is in the "*yyyy*-*mm*-*dd* *hh*:*mm*:*ss*[.*f...*]" format.

The driver ignores the length/indicator value when converting data from the timestamp C data type and assumes that the size of the data buffer is the size of the timestamp C data type. The length/indicator value is passed in the *StrLen\_or\_Ind* argument in **SQLPutData** and in the buffer specified with the *StrLen\_or\_IndPtr* argument in **SQLBindParameter**. The data buffer is specified with the *DataPtr* argument in **SQLPutData** and the *ParameterValuePtr* argument in **SQLBindParameter**."

### C to SQL: GUID — conversion table

Verbatim from https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-guid?view=sql-server-ver17.

"The identifier for the GUID ODBC C data type is:

SQL\_C\_GUID

The following table shows the ODBC SQL data types to which GUID C data may be converted. For an explanation of the columns and terms in the table, see [Converting Data from C to SQL Data Types](converting-data-from-c-to-sql-data-types)."

| SQL type identifier | Test | SQLSTATE |
| --- | --- | --- |
| SQL\_CHAR | Column byte length &gt;= 36 | n/a |
| SQL\_VARCHAR | Column byte length &lt; 36 | 22001 |
| SQL\_LONGVARCHAR | Data value is not a valid GUID | 22018 |
| SQL\_WCHAR | Column character length &gt;= 36 | n/a |
| SQL\_WVARCHAR | Column character length &lt; 36 | 22001 |
| SQL\_WLONGVARCHAR | Data value is not a valid GUID | 22018 |
| SQL\_GUID | None[a] | n/a |

[a] All hexadecimal values are valid as a GUID.

The function-specific table above names all six character SQL types and
`SQL_GUID` as legal GUID targets. The generic C Data Types footnote [k]
("SQL\_C\_GUID can be converted only to SQL\_CHAR or SQL\_WCHAR") conflicts
with it; the function-specific table governs, so the variable character forms
and `SQL_GUID` are defined pairs.

"The driver ignores the length/indicator value when converting data from the GUID C data type and assumes that the size of the data buffer is the size of the GUID C data type. The length/indicator value is passed in the *StrLen\_or\_Ind* argument in **SQLPutData** and in the buffer specified with the *StrLen\_or\_IndPtr* argument in **SQLBindParameter**. The data buffer is specified with the *DataPtr* argument in **SQLPutData** and the *ParameterValuePtr* argument in **SQLBindParameter**."

### C to SQL: Year-Month Intervals — conversion table

Verbatim from https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-year-month-intervals?view=sql-server-ver17.

"The identifiers for the year-month interval ODBC C data types are:

SQL\_C\_INTERVAL\_MONTH SQL\_C\_INTERVAL\_YEAR SQL\_C\_INTERVAL\_YEAR\_TO\_MONTH

The following table shows the ODBC SQL data types to which year-month interval C data may be converted. For an explanation of the columns and terms in the table, see [Converting Data from C to SQL Data Types](converting-data-from-c-to-sql-data-types)."

| SQL type identifier | Test | SQLSTATE |
| --- | --- | --- |
| SQL\_CHAR[a] SQL\_VARCHAR[a] SQL\_LONGVARCHAR[a] | Column byte length &gt;= Character byte length Column byte length &lt; Character byte length[a] Data value is not a valid interval literal | n/a 22001 22015 |
| SQL\_WCHAR[a] SQL\_WVARCHAR[a] SQL\_WLONGVARCHAR[a] | Column character length &gt;= Character length of data Column character length &lt; Character length of data[a] Data value is not a valid interval literal | n/a 22001 22015 |
| SQL\_TINYINT[b] SQL\_SMALLINT[b] SQL\_INTEGER[b] SQL\_BIGINT[b] SQL\_NUMERIC[b] SQL\_DECIMAL[b] | Conversion of a single-field interval did not result in truncation of whole digits Conversion resulted in truncation of whole digits | n/a 22003 |
| SQL\_INTERVAL\_MONTH SQL\_INTERVAL\_YEAR SQL\_INTERVAL\_YEAR\_TO\_MONTH | Data value was converted without truncation of any fields One or more fields of data value were truncated during conversion | n/a 22015 |

[a] All C interval data types can be converted to a character data type.

[b] If the type field in the interval structure is such that the interval is a single field (SQL\_YEAR or SQL\_MONTH), the interval C type can be converted to any exact numeric (SQL\_TINYINT, SQL\_SMALLINT, SQL\_INTEGER, SQL\_BIGINT, SQL\_DECIMAL, or SQL\_NUMERIC).

The default conversion of an interval C type is to the corresponding year-month interval SQL type.

### C to SQL: Day-Time Intervals — conversion table

Verbatim from https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-day-time-intervals?view=sql-server-ver17.

"The identifiers for the day-time interval ODBC C data types are:

SQL\_C\_INTERVAL\_DAY

SQL\_C\_INTERVAL\_HOUR

SQL\_C\_INTERVAL\_MINUTE

SQL\_C\_INTERVAL\_SECOND

SQL\_C\_INTERVAL\_DAY\_TO\_HOUR

SQL\_C\_INTERVAL\_DAY\_TO\_MINUTE

SQL\_C\_INTERVAL\_DAY\_TO\_SECOND

SQL\_C\_INTERVAL\_HOUR\_TO\_MINUTE

SQL\_C\_INTERVAL\_HOUR\_TO\_SECOND

SQL\_C\_INTERVAL\_MINUTE\_TO\_SECOND

The following table shows the ODBC SQL data types to which interval C data may be converted. For an explanation of the columns and terms in the table, see [Converting Data from C to SQL Data Types](converting-data-from-c-to-sql-data-types)."

| SQL type identifier | Test | SQLSTATE |
| --- | --- | --- |
| SQL\_CHAR[a] SQL\_VARCHAR[a] SQL\_LONGVARCHAR[a] | Column byte length &gt;= Character byte length Column byte length &lt; Character byte length[a] Data value is not a valid interval literal | n/a 22001 22015 |
| SQL\_WCHAR[a] SQL\_WVARCHAR[a] SQL\_WLONGVARCHAR[a] | Column character length &gt;= Character length of data Column character length &lt; Character length of data[a] Data value is not a valid interval literal | n/a 22001 22015 |
| SQL\_TINYINT[b] SQL\_SMALLINT[b] SQL\_INTEGER[b] SQL\_BIGINT[b] SQL\_NUMERIC[b] SQL\_DECIMAL[b] | Conversion of a single-field interval did not result in truncation of whole digits Conversion resulted in truncation of whole digits | n/a 22003 |
| SQL\_INTERVAL\_DAY SQL\_INTERVAL\_HOUR SQL\_INTERVAL\_MINUTE SQL\_INTERVAL\_SECOND SQL\_INTERVAL\_DAY\_TO\_HOUR SQL\_INTERVAL\_DAY\_TO\_MINUTE SQL\_INTERVAL\_DAY\_TO\_SECOND SQL\_INTERVAL\_HOUR\_TO\_MINUTE SQL\_INTERVAL\_HOUR\_TO\_SECOND SQL\_INTERVAL\_MINUTE\_TO\_SECOND | Data value was converted without truncation of any fields One or more fields of data value were truncated during conversion | n/a 22015 |

[a] All C interval data types can be converted to a character data type.

[b] If the type field in the interval structure is such that the interval is a single field (SQL\_DAY, SQL\_HOUR, SQL\_MINUTE, or SQL\_SECOND), the interval C type can be converted to any exact numeric (SQL\_TINYINT, SQL\_SMALLINT, SQL\_INTEGER, SQL\_BIGINT, SQL\_DECIMAL, or SQL\_NUMERIC).

The default conversion of an interval C type is to the corresponding day-time interval SQL type.

An interval C source therefore has character, single-field exact numeric, and
interval targets only. An approximate target is not in either table, and a
multi-field C interval has no exact numeric target (footnote [b] is limited to
a single-field interval structure).

### SQL to C: Day-Time Intervals — interval SQL source to exact numeric

Verbatim excerpt from https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-day-time-intervals?view=sql-server-ver17.

| C type identifier | Test | \**TargetValuePtr* | \**StrLen\_or\_IndPtr* | SQLSTATE |
| --- | --- | --- | --- | --- |
| SQL\_C\_STINYINT[b] SQL\_C\_UTINYINT[b] SQL\_C\_USHORT[b] SQL\_C\_SHORT[b] SQL\_C\_SLONG[b] SQL\_C\_ULONG[b] SQL\_C\_NUMERIC[b] SQL\_C\_BIGINT[b] | Interval precision was a single field and the data was converted without truncation Interval precision was a single field and truncated fractional Interval precision was a single field and truncated whole Interval precision was not a single field | Data Truncated data Truncated data Undefined | Size of the C data type Length of data Length of data Size of the C data type | n/a 01S07 22003 07006 |

[b] If the interval precision is a single field (one of DAY, HOUR, MINUTE, or SECOND), the interval SQL type can be converted to any exact numeric (SQL\_C\_STINYINT, SQL\_C\_UTINYINT, SQL\_C\_USHORT, SQL\_C\_SHORT, SQL\_C\_SLONG, SQL\_C\_ULONG, or SQL\_C\_NUMERIC).

The reverse direction states the same boundary explicitly: an exact numeric
target is `07006` when "Interval precision was not a single field".

### C Data Types — datetime structures, 2.x names, and SQL_C_GUID

Verbatim excerpts from https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17.

The datetime C structures:

```
struct tagDATE_STRUCT {
   SQLSMALLINT year;
   SQLUSMALLINT month;
   SQLUSMALLINT day;
} DATE_STRUCT;[a]

struct tagTIME_STRUCT {
   SQLUSMALLINT hour;
   SQLUSMALLINT minute;
   SQLUSMALLINT second;
} TIME_STRUCT;[a]

struct tagTIMESTAMP_STRUCT {
   SQLSMALLINT year;
   SQLUSMALLINT month;
   SQLUSMALLINT day;
   SQLUSMALLINT hour;
   SQLUSMALLINT minute;
   SQLUSMALLINT second;
   SQLUINTEGER fraction;[b]
} TIMESTAMP_STRUCT;[a]
```

- [a] "The values of the year, month, day, hour, minute, and second fields in the datetime C data types must conform to the constraints of the Gregorian calendar. (See [Constraints of the Gregorian Calendar](constraints-of-the-gregorian-calendar) later in this appendix.)"
- [b] "The value of the fraction field is the number of billionths of a second and ranges from 0 through 999,999,999 (1 less than 1 billion). For example, the value of the fraction field for a half-second is 500,000,000, for a thousandth of a second (one millisecond) is 1,000,000, for a millionth of a second (one microsecond) is 1,000, and for a billionth of a second (one nanosecond) is 1."
- [c] "In ODBC 2.*x*, the C date, time, and timestamp data types are SQL\_C\_DATE, SQL\_C\_TIME, and SQL\_C\_TIMESTAMP."
- [k] "SQL\_C\_GUID can be converted only to SQL\_CHAR or SQL\_WCHAR."

"All drivers must support all C data types. This is required because all drivers must support all C types to which SQL types that they support can be converted, and all drivers support at least one character SQL type. Because the character SQL type can be converted to and from all C types, all drivers must support all C types."

### SQL Data Types — 2.x names and datetime ranges

Verbatim excerpts from https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-data-types?view=sql-server-ver17.

| SQL type identifier[1] | Typical SQL datatype[2] | Typical type description |
| --- | --- | --- |
| SQL\_TYPE\_DATE[6] | DATE | Year, month, and day fields, conforming to the rules of the Gregorian calendar. (See [Constraints of the Gregorian Calendar](constraints-of-the-gregorian-calendar), later in this appendix.) |
| SQL\_TYPE\_TIME[6] | TIME(*p*) | Hour, minute, and second fields, with valid values for hours of 00 to 23, valid values for minutes of 00 to 59, and valid values for seconds of 00 to 61. Precision *p* indicates the seconds precision. |
| SQL\_TYPE\_TIMESTAMP[6] | TIMESTAMP(*p*) | Year, month, day, hour, minute, and second fields, with valid values as defined for the DATE and TIME data types. |

[6] "In ODBC *3.x*, the SQL date, time, and timestamp data types are SQL\_TYPE\_DATE, SQL\_TYPE\_TIME, and SQL\_TYPE\_TIMESTAMP, respectively; in ODBC *2.x*, the data types are SQL\_DATE, SQL\_TIME, and SQL\_TIMESTAMP."

### Descriptor datetime reporting — SQLBindParameter, SQLBindCol, SQLGetDescField, SQLGetDescRec, SQLSetDescField

Verbatim excerpts from the pages above.

**SQLBindParameter — ValueType Argument:**

"The *ValueType* argument specifies the C data type of the parameter. This argument sets the SQL\_DESC\_TYPE, SQL\_DESC\_CONCISE\_TYPE, and SQL\_DESC\_DATETIME\_INTERVAL\_CODE fields of the APD. This must be one of the values in the [C Data Types](../appendixes/c-data-types) section of Appendix D: Data Types."

"If the *ValueType* argument is one of the datetime data types, the SQL\_DESC\_TYPE field of the *ParameterNumber* record of the APD is set to SQL\_DATETIME, the SQL\_DESC\_CONCISE\_TYPE field of the *ParameterNumber* record of the APD is set to the concise datetime C data type, and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field of the *ParameterNumber* record is set to a subcode for the specific datetime data type. (See [Appendix D: Data Types](../appendixes/appendix-d-data-types).)"

**SQLBindParameter — ParameterType Argument:**

"This must be one of the values listed in the [SQL Data Types](../appendixes/sql-data-types) section of Appendix D: Data Types, or it must be a driver-specific value. This argument sets the SQL\_DESC\_TYPE, SQL\_DESC\_CONCISE\_TYPE, and SQL\_DESC\_DATETIME\_INTERVAL\_CODE fields of the IPD."

"If the *ParameterType* argument is one of the datetime identifiers, the SQL\_DESC\_TYPE field of the IPD is set to SQL\_DATETIME, the SQL\_DESC\_CONCISE\_TYPE field of the IPD is set to the concise datetime SQL data type, and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field is set to the appropriate datetime subcode value."

**SQLBindParameter — Argument Mappings (APD and IPD):**

"Sets SQL\_DESC\_TYPE and SQL\_DESC\_CONCISE\_TYPE to the value of *ValueType*, except that if *ValueType* is one of the concise identifiers of a datetime or interval subtype, it sets SQL\_DESC\_TYPE to SQL\_DATETIME or SQL\_INTERVAL, respectively, sets SQL\_DESC\_CONCISE\_TYPE to the concise identifier, and sets SQL\_DESC\_DATETIME\_INTERVAL\_CODE to the corresponding datetime or interval subcode."

"Sets SQL\_DESC\_TYPE and SQL\_DESC\_CONCISE\_TYPE to the value of *ParameterType*, except that if *ParameterType* is one of the concise identifiers of a datetime or interval subtype, it sets SQL\_DESC\_TYPE to SQL\_DATETIME or SQL\_INTERVAL, respectively, sets SQL\_DESC\_CONCISE\_TYPE to the concise identifier, and sets SQL\_DESC\_DATETIME\_INTERVAL\_CODE to the corresponding datetime or interval subcode."

**SQLBindCol — Argument Mappings:**

"Sets SQL\_DESC\_TYPE and SQL\_DESC\_CONCISE\_TYPE to the value of *TargetType*, except that if *TargetType* is one of the concise identifiers of a datetime or interval subtype, it sets SQL\_DESC\_TYPE to SQL\_DATETIME or SQL\_INTERVAL, respectively; sets SQL\_DESC\_CONCISE\_TYPE to the concise identifier; and sets SQL\_DESC\_DATETIME\_INTERVAL\_CODE to the corresponding datetime or interval subcode."

**SQLSetDescField — SQL\_DESC\_CONCISE\_TYPE:**

"This SQLSMALLINT header field specifies the concise data type for all data types, including the datetime and interval data types."

"The values in the SQL\_DESC\_CONCISE\_TYPE, SQL\_DESC\_TYPE, and SQL\_DESC\_DATETIME\_INTERVAL\_CODE fields are interdependent. Each time one of the fields is set, the other must also be set. SQL\_DESC\_CONCISE\_TYPE can be set by a call to **SQLBindCol** or **SQLBindParameter**, or **SQLSetDescField**. SQL\_DESC\_TYPE can be set by a call to **SQLSetDescField** or **SQLSetDescRec**."

"If SQL\_DESC\_CONCISE\_TYPE is set to a concise data type other than an interval or datetime data type, the SQL\_DESC\_TYPE field is set to the same value and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field is set to 0."

"If SQL\_DESC\_CONCISE\_TYPE is set to the concise datetime or interval data type, the SQL\_DESC\_TYPE field is set to the corresponding verbose type (SQL\_DATETIME or SQL\_INTERVAL) and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field is set to the appropriate subcode."

**SQLSetDescField — SQL\_DESC\_DATETIME\_INTERVAL\_CODE:**

"This SQLSMALLINT record field contains the subcode for the specific datetime or interval data type when the SQL\_DESC\_TYPE field is SQL\_DATETIME or SQL\_INTERVAL. This is true for both SQL and C data types. The code consists of the data type name with "CODE" substituted for either "TYPE" or "C\_TYPE" (for datetime types), or "CODE" substituted for "INTERVAL" or "C\_INTERVAL" (for interval types)."

| Datetime types | DATETIME\_INTERVAL\_CODE |
| --- | --- |
| SQL\_TYPE\_DATE/SQL\_C\_TYPE\_DATE | SQL\_CODE\_DATE |
| SQL\_TYPE\_TIME/SQL\_C\_TYPE\_TIME | SQL\_CODE\_TIME |
| SQL\_TYPE\_TIMESTAMP/ SQL\_C\_TYPE\_TIMESTAMP | SQL\_CODE\_TIMESTAMP |

**SQLSetDescField — SQL\_DESC\_TYPE:**

"This SQLSMALLINT record field specifies the concise SQL or C data type for all data types except datetime and interval data types. For the datetime and interval data types, this field specifies the verbose data type, which is SQL\_DATETIME or SQL\_INTERVAL."

"Whenever this field contains SQL\_DATETIME or SQL\_INTERVAL, the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field must contain the appropriate subcode for the concise type. For datetime data types, SQL\_DESC\_TYPE contains SQL\_DATETIME, and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field contains a subcode for the specific datetime data type. For interval data types, SQL\_DESC\_TYPE contains SQL\_INTERVAL and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field contains a subcode for the specific interval data type."

"If SQL\_DESC\_TYPE is set to a concise data type other than an interval or datetime data type, the SQL\_DESC\_CONCISE\_TYPE field is set to the same value and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field is set to 0."

**SQLGetDescField — Returns and applicable SQLSTATEs:**

"SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, SQL\_NO\_DATA, or SQL\_INVALID\_HANDLE."

"SQL\_NO\_DATA is returned if *RecNumber* is greater than the current number of descriptor records."

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07009 | Invalid descriptor index | (DM) The *RecNumber* argument was equal to 0, the SQL\_ATTR\_USE\_BOOKMARK statement attribute was SQL\_UB\_OFF, and the *DescriptorHandle* argument was an IRD handle. (This error can be returned for an explicitly allocated descriptor only if the descriptor is associated with a statement handle.) The *FieldIdentifier* argument was a record field, the *RecNumber* argument was 0, and the *DescriptorHandle* argument was an IPD handle. The *RecNumber* argument was less than 0. |
| HY007 | Associated statement is not prepared | *DescriptorHandle* was associated with a *StatementHandle* as an IRD, and the associated statement handle had not been prepared or executed. |
| HY010 | Function sequence error | (DM) *DescriptorHandle* was associated with a *StatementHandle* for which an asynchronously executing function (not this one) was called and was still executing when this function was called. (DM) *DescriptorHandle* was associated with a *StatementHandle* for which **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) An asynchronously executing function was called for the connection handle that is associated with the *DescriptorHandle*. This asynchronous function was still executing when the **SQLGetDescField** function was called. |
| HY021 | Inconsistent descriptor information | The SQL\_DESC\_TYPE and SQL\_DESC\_DATETIME\_INTERVAL\_CODE fields do not form a valid ODBC SQL type, a valid driver-specific SQL type (for IPDs), or a valid ODBC C type (for APDs or ARDs). |
| HY090 | Invalid string or buffer length | (DM) *\*ValuePtr* was a character string, and *BufferLength* was less than zero. |
| HY091 | Invalid descriptor field identifier | *FieldIdentifier* was not an ODBC-defined field and was not an implementation-defined value.*FieldIdentifier* was undefined for the *DescriptorHandle*. |

**SQLGetDescRec — Arguments, Returns, and applicable SQLSTATEs:**

"*TypePtr* [Output] A pointer to a buffer in which to return the value of the SQL\_DESC\_TYPE field for the descriptor record."

"*SubTypePtr* [Output] For records whose type is SQL\_DATETIME or SQL\_INTERVAL, this is a pointer to a buffer in which to return the value of the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field."

"*LengthPtr* [Output] A pointer to a buffer in which to return the value of the SQL\_DESC\_OCTET\_LENGTH field for the descriptor record."

"SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, SQL\_NO\_DATA, or SQL\_INVALID\_HANDLE."

"SQL\_NO\_DATA is returned if *RecNumber* is greater than the current number of descriptor records."

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07009 | Invalid descriptor index | The *FieldIdentifier* argument was a record field, the *RecNumber* argument was set to 0, and the *DescriptorHandle* argument was an IPD handle. (DM) The *RecNumber* argument was set to 0, and the SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_OFF, and the *DescriptorHandle* argument was an IRD handle. The *RecNumber* argument was less than 0. |
| HY007 | Associated statement is not prepared | *DescriptorHandle* was associated with an IRD, and the associated statement handle was not in the prepared or executed state. |
| HY010 | Function sequence error | (DM) *DescriptorHandle* was associated with a *StatementHandle* for which an asynchronously executing function (not this one) was called and was still executing when this function was called. (DM) *DescriptorHandle* was associated with a *StatementHandle* for which **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) An asynchronously executing function was called for the connection handle that is associated with the *DescriptorHandle*. This asynchronous function was still executing when **SQLGetDescRec** was called. |

**SQLBindCol — Returns and applicable SQLSTATEs:**

"SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE."

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07006 | Restricted data type attribute violation | (DM) The *ColumnNumber* argument was 0, and the *TargetType* argument was not SQL\_C\_BOOKMARK or SQL\_C\_VARBOOKMARK. |
| 07009 | Invalid descriptor index | The value specified for the argument *ColumnNumber* exceeded the maximum number of columns in the result set. |
| HY003 | Invalid application buffer type | The argument *TargetType* was neither a valid data type nor SQL\_C\_DEFAULT. |
| HY090 | Invalid string or buffer length | (DM) The value specified for the argument *BufferLength* was less than 0. (DM) The driver was an ODBC 2.*x* driver, the *ColumnNumber* argument was set to 0, and the value specified for the argument *BufferLength* was not equal to 4. |

### Parameter arrays — SQLSetStmtAttr

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17.

**Returns**

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

**SQLSTATE rows applicable to the parameter-array attributes**

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01S02 | Option value changed | The driver did not support the value specified in *ValuePtr*, or the value specified in *ValuePtr* was invalid because of implementation working conditions, so the driver substituted a similar value. (**SQLGetStmtAttr** can be called to determine the temporarily substituted value.) The substitute value is valid for the *StatementHandle* until the cursor is closed, at which point the statement attribute reverts to its previous value. The statement attributes that can be changed are: SQL_ATTR_CONCURRENCY SQL_ATTR_CURSOR_TYPE SQL_ATTR_KEYSET_SIZE SQL_ATTR_MAX_LENGTH SQL_ATTR_MAX_ROWS SQL_ATTR_QUERY_TIMEOUT SQL_ATTR_ROW_ARRAY_SIZE SQL_ATTR_SIMULATE_CURSOR (Function returns SQL_SUCCESS_WITH_INFO.) |
| HY009 | Invalid use of null pointer | The *Attribute* argument identified a statement attribute that required a string attribute, and the *ValuePtr* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLSetStmtAttr** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY024 | Invalid attribute value | Given the specified *Attribute* value, an invalid value was specified in *ValuePtr*. (The Driver Manager returns this SQLSTATE only for connection and statement attributes that accept a discrete set of values, such as SQL_ATTR_ACCESS_MODE or SQL_ATTR_ASYNC_ENABLE. For all other connection and statement attributes, the driver must verify the value specified in *ValuePtr*.) The *Attribute* argument was SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC, and *ValuePtr* was an explicitly allocated descriptor handle that is not on the same connection as the *StatementHandle* argument. |
| HY090 | Invalid string or buffer length | (DM) *\*ValuePtr* is a character string, and the *StringLength* argument was less than 0 but was not SQL_NTS. |
| HY092 | Invalid attribute/option identifier | (DM) The value specified for the argument *Attribute* was not valid for the version of ODBC supported by the driver. (DM) The value specified for the argument *Attribute* was a read-only attribute. |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC statement attribute for the version of ODBC supported by the driver but was not supported by the driver. The *Attribute* argument was SQL_ATTR_ASYNC_ENABLE, and a call to **SQLGetInfo** with an *InfoType* of SQL_ASYNC_MODE returns SQL_AM_CONNECTION. The *Attribute* argument was SQL_ATTR_ENABLE_AUTO_IPD, and the value of the connection attribute SQL_ATTR_AUTO_IPD was SQL_FALSE. |

**Statement Attributes That Set Descriptor Fields** (the parameter-array rows)

| Statement attribute | Header field | Desc. |
| --- | --- | --- |
| SQL_ATTR_PARAM_BIND_OFFSET_PTR | SQL_DESC_BIND_OFFSET_PTR | APD |
| SQL_ATTR_PARAM_BIND_TYPE | SQL_DESC_BIND_TYPE | APD |
| SQL_ATTR_PARAM_OPERATION_PTR | SQL_DESC_ARRAY_STATUS_PTR | APD |
| SQL_ATTR_PARAM_STATUS_PTR | SQL_DESC_ARRAY_STATUS_PTR | IPD |
| SQL_ATTR_PARAMS_PROCESSED_PTR | SQL_DESC_ROWS_PROCESSED_PTR | IPD |
| SQL_ATTR_PARAMSET_SIZE | SQL_DESC_ARRAY_SIZE | APD |

**Statement Attributes** (the six parameter-array descriptions)

> SQL_ATTR_PARAM_BIND_OFFSET_PTR (ODBC 3.0): An SQLULEN * value that points to an offset added to pointers to change binding of dynamic parameters. If this field is non-null, the driver dereferences the pointer, adds the dereferenced value to each of the deferred fields in the descriptor record (SQL_DESC_DATA_PTR, SQL_DESC_INDICATOR_PTR, and SQL_DESC_OCTET_LENGTH_PTR), and uses the new pointer values when binding. It is set to null by default. The bind offset is always added directly to the SQL_DESC_DATA_PTR, SQL_DESC_INDICATOR_PTR, and SQL_DESC_OCTET_LENGTH_PTR fields. If the offset is changed to a different value, the new value is still added directly to the value in the descriptor field. The new offset is not added to the field value plus any earlier offsets. For more information, see Parameter Binding Offsets. Setting this statement attribute sets the SQL_DESC_BIND_OFFSET_PTR field in the APD header.

> SQL_ATTR_PARAM_BIND_TYPE (ODBC 3.0): An SQLULEN value that indicates the binding orientation to be used for dynamic parameters. This field is set to SQL_PARAM_BIND_BY_COLUMN (the default) to select column-wise binding. To select row-wise binding, this field is set to the length of the structure or an instance of a buffer that will be bound to a set of dynamic parameters. This length must include space for all of the bound parameters and any padding of the structure or buffer to ensure that when the address of a bound parameter is incremented with the specified length, the result will point to the beginning of the same parameter in the next set of parameters. When using the sizeof operator in ANSI C, this behavior is guaranteed. For more information, see Binding Arrays of Parameters. Setting this statement attribute sets the SQL_DESC_BIND_TYPE field in the APD header.

> SQL_ATTR_PARAM_OPERATION_PTR (ODBC 3.0): An SQLUSMALLINT * value that points to an array of SQLUSMALLINT values used to ignore a parameter during execution of a SQL statement. Each value is set to either SQL_PARAM_PROCEED (for the parameter to be executed) or SQL_PARAM_IGNORE (for the parameter to be ignored). A set of parameters can be ignored during processing by setting the status value in the array pointed to by SQL_DESC_ARRAY_STATUS_PTR in the APD to SQL_PARAM_IGNORE. A set of parameters is processed if its status value is set to SQL_PARAM_PROCEED or if no elements in the array are set. This statement attribute can be set to a null pointer, in which case the driver does not return parameter status values. This attribute can be set at any time, but the new value is not used until the next time SQLExecDirect or SQLExecute is called. This attribute is ignored when there is no bound parameter. For more information, see Using Arrays of Parameters. Setting this statement attribute sets the SQL_DESC_ARRAY_STATUS_PTR field in the APD header.

> SQL_ATTR_PARAM_STATUS_PTR (ODBC 3.0): An SQLUSMALLINT * value that points to an array of SQLUSMALLINT values containing status information for each row of parameter values after a call to SQLExecute or SQLExecDirect. This field is required only if PARAMSET_SIZE is greater than 1. The status values can contain the following values: SQL_PARAM_SUCCESS: The SQL statement was successfully executed for this set of parameters. SQL_PARAM_SUCCESS_WITH_INFO: The SQL statement was successfully executed for this set of parameters; however, warning information is available in the diagnostics data structure. SQL_PARAM_ERROR: There was an error in processing this set of parameters. Additional error information is available in the diagnostics data structure. SQL_PARAM_UNUSED: This parameter set was unused, possibly due to the fact that some previous parameter set caused an error that aborted further processing, or because SQL_PARAM_IGNORE was set for that set of parameters in the array specified by the SQL_ATTR_PARAM_OPERATION_PTR. SQL_PARAM_DIAG_UNAVAILABLE: The driver treats arrays of parameters as a monolithic unit and so does not generate this level of error information. This statement attribute can be set to a null pointer, in which case the driver does not return parameter status values. This attribute can be set at any time, but the new value is not used until the next time SQLExecute or SQLExecDirect is called. Note that setting this attribute can affect the output parameter behavior implemented by the driver. For more information, see Using Arrays of Parameters. Setting this statement attribute sets the SQL_DESC_ARRAY_STATUS_PTR field in the IPD header.

> SQL_ATTR_PARAMS_PROCESSED_PTR (ODBC 3.0): An SQLULEN * record field that points to a buffer in which to return the number of sets of parameters that have been processed, including error sets. No number will be returned if this is a null pointer. Setting this statement attribute sets the SQL_DESC_ROWS_PROCESSED_PTR field in the IPD header. If the call to SQLExecDirect or SQLExecute that fills in the buffer pointed to by this attribute does not return SQL_SUCCESS or SQL_SUCCESS_WITH_INFO, the contents of the buffer are undefined. For more information, see Using Arrays of Parameters.

> SQL_ATTR_PARAMSET_SIZE (ODBC 3.0): An SQLULEN value that specifies the number of values for each parameter. If SQL_ATTR_PARAMSET_SIZE is greater than 1, SQL_DESC_DATA_PTR, SQL_DESC_INDICATOR_PTR, and SQL_DESC_OCTET_LENGTH_PTR of the APD point to arrays. The cardinality of each array is equal to the value of this field. This attribute is ignored when there is no bound parameter. For more information, see Using Arrays of Parameters. Setting this statement attribute sets the SQL_DESC_ARRAY_SIZE field in the APD header.

### Parameter arrays — SQLSetDescField

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17.

**Returns**

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

**SQLSTATE rows applicable to the parameter-array header fields**

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01S02 | Option value changed | The driver did not support the value specified in *\*ValuePtr* (if *ValuePtr* was a pointer) or the value in *ValuePtr* (if *ValuePtr* was an integer value), or *\*ValuePtr* was invalid because of implementation working conditions, so the driver substituted a similar value. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07009 | Invalid descriptor index | The *FieldIdentifier* argument was a record field, the *RecNumber* argument was 0, and the *DescriptorHandle* argument referred to an IPD handle. The *RecNumber* argument was less than 0, and the *DescriptorHandle* argument referred to an ARD or an APD. The *RecNumber* argument was greater than the maximum number of columns or parameters that the data source can support, and the *DescriptorHandle* argument referred to an APD or ARD. (DM) The *FieldIdentifier* argument was SQL_DESC_COUNT, and *\*ValuePtr* argument was less than 0. The *RecNumber* argument was equal to 0, and the *DescriptorHandle* argument referred to an implicitly allocated APD. (This error does not occur with an explicitly allocated application descriptor, because it is not known whether an explicitly allocated application descriptor is an APD or ARD until execute time.) |
| HY016 | Cannot modify an implementation row descriptor | The *DescriptorHandle* argument was associated with an IRD, and the *FieldIdentifier* argument was not SQL_DESC_ARRAY_STATUS_PTR or SQL_DESC_ROWS_PROCESSED_PTR. |
| HY021 | Inconsistent descriptor information | The SQL_DESC_TYPE and SQL_DESC_DATETIME_INTERVAL_CODE fields do not form a valid ODBC SQL type or a valid driver-specific SQL type (for IPDs) or a valid ODBC C type (for APDs or ARDs). Descriptor information checked during a consistency check was not consistent. (See "Consistency Check" in **SQLSetDescRec**.) |
| HY090 | Invalid string or buffer length | (DM) *\*ValuePtr* is a character string, and *BufferLength* was less than zero but was not equal to SQL_NTS. (DM) The driver was an ODBC 2.*x* driver, the descriptor was an ARD, the *ColumnNumber* argument was set to 0, and the value specified for the argument *BufferLength* was not equal to 4. |
| HY091 | Invalid descriptor field identifier | The value specified for the *FieldIdentifier* argument was not an ODBC-defined field and was not an implementation-defined value. The *FieldIdentifier* argument was invalid for the *DescriptorHandle* argument. The *FieldIdentifier* argument was a read-only, ODBC-defined field. |
| HY092 | Invalid attribute/option identifier | The value in *\*ValuePtr* was not valid for the *FieldIdentifier* argument. The *FieldIdentifier* argument was SQL_DESC_UNNAMED, and *ValuePtr* was SQL_NAMED. |

**Header Fields** (the parameter-array header fields)

> **SQL_DESC_ARRAY_SIZE [Application descriptors]** In ARDs, this SQLULEN header field specifies the number of rows in the rowset. This is the number of rows to be returned by a call to **SQLFetch** or **SQLFetchScroll** or to be operated on by a call to **SQLBulkOperations** or **SQLSetPos**.
>
> In APDs, this SQLULEN header field specifies the number of values for each parameter.
>
> The default value of this field is 1. If SQL_DESC_ARRAY_SIZE is greater than 1, SQL_DESC_DATA_PTR, SQL_DESC_INDICATOR_PTR, and SQL_DESC_OCTET_LENGTH_PTR of the APD or ARD point to arrays. The cardinality of each array is equal to the value of this field.
>
> This field in the ARD can also be set by calling **SQLSetStmtAttr** with the SQL_ATTR_ROW_ARRAY_SIZE attribute. This field in the APD can also be set by calling **SQLSetStmtAttr** with the SQL_ATTR_PARAMSET_SIZE attribute.

> **SQL_DESC_ARRAY_STATUS_PTR [All]** For each descriptor type, this SQLUSMALLINT * header field points to an array of SQLUSMALLINT values. These arrays are named as follows: row status array (IRD), parameter status array (IPD), row operation array (ARD), and parameter operation array (APD).
>
> In the IPD, this header field points to a parameter status array containing status information for each set of parameter values after a call to **SQLExecute** or **SQLExecDirect**. If the call to **SQLExecute** or **SQLExecDirect** did not return SQL_SUCCESS or SQL_SUCCESS_WITH_INFO, the contents of the array pointed to by this field are undefined. The application must allocate an array of SQLUSMALLINTs and set this field to point to the array. The driver will populate the array - unless the SQL_DESC_ARRAY_STATUS_PTR field is set to a null pointer, in which case no status values are generated and the array is not populated. The elements in the array can contain the following values:
>
> - SQL_PARAM_SUCCESS: The SQL statement was successfully executed for this set of parameters.
> - SQL_PARAM_SUCCESS_WITH_INFO: The SQL statement was successfully executed for this set of parameters; however, warning information is available in the diagnostics data structure.
> - SQL_PARAM_ERROR: An error occurred in processing this set of parameters. Additional error information is available in the diagnostics data structure.
> - SQL_PARAM_UNUSED: This parameter set was unused, possibly due to the fact that some previous parameter set caused an error that aborted further processing, or because SQL_PARAM_IGNORE was set for that set of parameters in the array specified by the SQL_DESC_ARRAY_STATUS_PTR field of the APD.
> - SQL_PARAM_DIAG_UNAVAILABLE: Diagnostic information is not available. An example of this is when the driver treats arrays of parameters as a monolithic unit and so does not generate this level of error information.
>
> This field in the IPD can also be set by calling **SQLSetStmtAttr** with the SQL_ATTR_PARAM_STATUS_PTR attribute.
>
> In the APD, this header field points to a parameter operation array of values that can be set by the application to indicate whether this set of parameters is to be ignored when **SQLExecute** or **SQLExecDirect** is called. The elements in the array can contain the following values:
>
> - SQL_PARAM_PROCEED: The set of parameters is included in the **SQLExecute** or **SQLExecDirect** call.
> - SQL_PARAM_IGNORE: The set of parameters is excluded from the **SQLExecute** or **SQLExecDirect** call.
>
> If no elements of the array are set, all sets of parameters in the array are used in the **SQLExecute** or **SQLExecDirect** calls. If the value in the SQL_DESC_ARRAY_STATUS_PTR field of the APD is a null pointer, all sets of parameters are used; the interpretation is the same as if the pointer pointed to a valid array and all elements of the array were SQL_PARAM_PROCEED.
>
> This field in the APD can also be set by calling **SQLSetStmtAttr** with the SQL_ATTR_PARAM_OPERATION_PTR attribute.

> **SQL_DESC_BIND_OFFSET_PTR [Application descriptors]** This SQLLEN * header field points to the binding offset. It is set to a null pointer by default. If this field is not a null pointer, the driver dereferences the pointer and adds the dereferenced value to each of the deferred fields that has a non-null value in the descriptor record (SQL_DESC_DATA_PTR, SQL_DESC_INDICATOR_PTR, and SQL_DESC_OCTET_LENGTH_PTR) at fetch time and uses the new pointer values when binding.
>
> The binding offset is always added directly to the values in the SQL_DESC_DATA_PTR, SQL_DESC_INDICATOR_PTR, and SQL_DESC_OCTET_LENGTH_PTR fields. If the offset is changed to a different value, the new value is still added directly to the value in each descriptor field. The new offset is not added to the field value plus any earlier offset.
>
> This field is a *deferred field*: It is not used at the time it is set but is used at a later time by the driver when it needs to determine addresses for data buffers.
>
> This field in the ARD can also be set by calling **SQLSetStmtAttr** with the SQL_ATTR_ROW_BIND_OFFSET_PTR attribute. This field in the ARD can also be set by calling **SQLSetStmtAttr** with the SQL_ATTR_PARAM_BIND_OFFSET_PTR attribute.
>
> For more information, see the description of row-wise binding in [SQLFetchScroll](sqlfetchscroll-function) and [SQLBindParameter](sqlbindparameter-function).

> **SQL_DESC_BIND_TYPE [Application descriptors]** This SQLUINTEGER header field sets the binding orientation to be used for binding either columns or parameters.
>
> In ARDs, this field specifies the binding orientation when **SQLFetchScroll** or **SQLFetch** is called on the associated statement handle.
>
> To select column-wise binding for columns, this field is set to SQL_BIND_BY_COLUMN (the default).
>
> This field in the ARD can also be set by calling **SQLSetStmtAttr** with the SQL_ATTR_ROW_BIND_TYPE *Attribute*.
>
> In APDs, this field specifies the binding orientation to be used for dynamic parameters.
>
> To select column-wise binding for parameters, this field is set to SQL_BIND_BY_COLUMN (the default).
>
> This field in the APD can also be set by calling **SQLSetStmtAttr** with the SQL_ATTR_PARAM_BIND_TYPE *Attribute*.

> **SQL_DESC_ROWS_PROCESSED_PTR [Implementation descriptors]** In an IRD, this SQLULEN * header field points to a buffer containing the number of rows fetched after a call to **SQLFetch** or **SQLFetchScroll**, or the number of rows affected in a bulk operation performed by a call to **SQLBulkOperations** or **SQLSetPos**, including error rows.
>
> In an IPD, this SQLUINTEGER * header field points to a buffer containing the number of sets of parameters that have been processed, including error sets. No number will be returned if this is a null pointer.
>
> SQL_DESC_ROWS_PROCESSED_PTR is valid only after SQL_SUCCESS or SQL_SUCCESS_WITH_INFO has been returned after a call to **SQLFetch** or **SQLFetchScroll** (for an IRD field) or **SQLExecute**, **SQLExecDirect**, or **SQLParamData** (for an IPD field). If the call that fills in the buffer pointed to by this field does not return SQL_SUCCESS or SQL_SUCCESS_WITH_INFO, the contents of the buffer are undefined, unless it returns SQL_NO_DATA, in which case the value in the buffer is set to 0.
>
> This field in the ARD can also be set by calling **SQLSetStmtAttr** with the SQL_ATTR_ROWS_FETCHED_PTR attribute. This field in the APD can also be set by calling **SQLSetStmtAttr** with the SQL_ATTR_PARAMS_PROCESSED_PTR attribute.
>
> The buffer pointed to by this field is allocated by the application. It is a deferred output buffer that is set by the driver. It is set to a null pointer by default.

### Parameter arrays — SQLBindParameter

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17.
The Returns and SQLSTATE table are in the SQLBindParameter digest above; the
array-specific sections follow.

**ParameterValuePtr Argument** (array paragraphs)

> If \**StrLen_or_IndPtr* is the result of the SQL_LEN_DATA_AT_EXEC(*length*) macro or SQL_DATA_AT_EXEC, then *ParameterValuePtr* is an application-defined pointer value that is associated with the parameter. It is returned to the application through **SQLParamData**. For example, *ParameterValuePtr* might be a non-zero token such as a parameter number, a pointer to data, or a pointer to a structure that the application used to bind input parameters. However, note that if the parameter is an input/output parameter, *ParameterValuePtr* must be a pointer to a buffer where the output value will be stored. If the value in the SQL_ATTR_PARAMSET_SIZE statement attribute is greater than 1, the application can use the value pointed to by the SQL_ATTR_PARAMS_PROCESSED_PTR statement attribute together with the *ParameterValuePtr* argument. For example, *ParameterValuePtr* might point to an array of values and the application might use the value pointed to by SQL_ATTR_PARAMS_PROCESSED_PTR to retrieve the correct value from the array. For more information, see "Passing Parameter Values" later in this section.
>
> If the *InputOutputType* argument is SQL_PARAM_INPUT_OUTPUT or SQL_PARAM_OUTPUT, *ParameterValuePtr* points to a buffer in which the driver returns the output value. If the procedure returns one or more result sets, the \**ParameterValuePtr* buffer is not guaranteed to be set until all result sets/row counts have been processed. If the buffer is not set until processing is complete, the output parameters and return values are unavailable until **SQLMoreResults** returns SQL_NO_DATA. Calling **SQLCloseCursor** or **SQLFreeStmt** with an Option of SQL_CLOSE will cause these values to be discarded.
>
> If the value in the SQL_ATTR_PARAMSET_SIZE statement attribute is greater than 1, *ParameterValuePtr* points to an array. A single SQL statement processes the complete array of input values for an input or input/output parameter and returns an array of output values for an input/output or output parameter.

**BufferLength Argument** (array paragraphs)

> For character and binary C data, the *BufferLength* argument specifies the length of the \**ParameterValuePtr* buffer (if it is a single element) or the length of an element in the \**ParameterValuePtr* array (if the value in the SQL_ATTR_PARAMSET_SIZE statement attribute is greater than 1). This argument sets the SQL_DESC_OCTET_LENGTH record field of the APD. If the application specifies multiple values, *BufferLength* is used to determine the location of values in the \**ParameterValuePtr* array, both on input and on output. For input/output and output parameters, it is used to determine whether to truncate character and binary C data on output:
>
> - For character C data, if the number of bytes available to return is greater than or equal to *BufferLength*, the data in \**ParameterValuePtr* is truncated to *BufferLength* less the length of a null-termination character and is null-terminated by the driver.
> - For binary C data, if the number of bytes available to return is greater than *BufferLength*, the data in \**ParameterValuePtr* is truncated to *BufferLength* bytes.
>
> For all other types of C data, the *BufferLength* argument is ignored. The length of the \**ParameterValuePtr* buffer (if it is a single element) or the length of an element in the \**ParameterValuePtr* array (if the application calls **SQLSetStmtAttr** with an *Attribute* argument of SQL_ATTR_PARAMSET_SIZE to specify multiple values for each parameter) is assumed to be the length of the C data type.

**StrLen_or_IndPtr Argument** (array paragraph)

> If the value in the SQL_ATTR_PARAMSET_SIZE statement attribute is greater than 1, *StrLen_or_IndPtr* points to an array of SQLLEN values. These can be any of the values listed earlier in this section and are processed with a single SQL statement.

**Using Arrays of Parameters**

> When an application prepares a statement with parameter markers and passes in an array of parameters, there are two different ways this can be executed. One way is for the driver to rely on the array-processing capabilities of the back end, in which case the whole statement with the array of parameters is treated as one atomic unit. Oracle is an example of a data source that supports array processing capabilities. Another way to implement this feature is for the driver to generate a batch of SQL statements, one SQL statement for each set of parameters in the parameter array, and execute the batch. Arrays of parameters cannot be used with an **UPDATE WHERE CURRENT OF** statement.
>
> When an array of parameters is processed, individual result sets/row counts (one for each parameter set) can be available or result sets/rows counts can be rolled up into one. The SQL_PARAM_ARRAY_ROW_COUNTS option in **SQLGetInfo** indicates whether row counts are available for each set of parameters (SQL_PARC_BATCH) or only one row count is available (SQL_PARC_NO_BATCH).
>
> The SQL_PARAM_ARRAY_SELECTS option in **SQLGetInfo** indicates whether a result set is available for each set of parameters (SQL_PAS_BATCH) or only one result set is available (SQL_PAS_NO_BATCH). If the driver does not allow a result set-generating statement to be executed with an array of parameters, SQL_PARAM_ARRAY_SELECTS returns SQL_PAS_NO_SELECT.
>
> For more information, see [SQLGetInfo Function](sqlgetinfo-function).
>
> To support arrays of parameters, the SQL_ATTR_PARAMSET_SIZE statement attribute is set to specify the number of values for each parameter. If the field is greater than 1, the SQL_DESC_DATA_PTR, SQL_DESC_INDICATOR_PTR, and SQL_DESC_OCTET_LENGTH_PTR fields of the APD must point to arrays. The cardinality of each array is equal to the value of SQL_ATTR_PARAMSET_SIZE.
>
> The SQL_DESC_ROWS_PROCESSED_PTR field of the APD points to a buffer that contains the number of sets of parameters that have been processed, including error sets. As each set of parameters is processed, the driver stores a new value in the buffer. No number will be returned if this is a null pointer. When arrays of parameters are used, the value pointed to by the SQL_DESC_ROWS_PROCESSED_PTR field of the APD is populated even if SQL_ERROR is returned by the setting function. If SQL_NEED_DATA is returned, the value pointed to by the SQL_DESC_ROWS_PROCESSED_PTR field of the APD is set to the set of parameters that is being processed.
>
> What occurs when an array of parameters is bound and an **UPDATE WHERE CURRENT OF** statement is executed is driver-defined.

**Column-Wise Parameter Binding**

> In column-wise binding, the application binds separate parameter and length/indicator arrays to each parameter.
>
> To use column-wise binding, the application first sets the SQL_ATTR_PARAM_BIND_TYPE statement attribute to SQL_PARAM_BIND_BY_COLUMN. (This is the default.) For each column to be bound, the application performs the following steps:
>
> 1. Allocates a parameter buffer array.
> 2. Allocates an array of length/indicator buffers.
>
>    Note
>
>    If the application writes directly to descriptors when column-wise binding is used, separate arrays can be used for length and indicator data.
> 3. Calls **SQLBindParameter** with the following arguments:
>
>    - *ValueType* is the C type of a single element in the parameter buffer array.
>    - *ParameterType* is the SQL type of the parameter.
>    - *ParameterValuePtr* is the address of the parameter buffer array.
>    - *BufferLength* is the size of a single element in the parameter buffer array. The *BufferLength* argument is ignored when the data is fixed-length data.
>    - *StrLen_or_IndPtr* is the address of the length/indicator array.
>
> For more information about how this information is used, see "ParameterValuePtr Argument" in "Comments," later in this section. For more information about column-wise binding of parameters, see [Binding Arrays of Parameters](../develop-app/binding-arrays-of-parameters).

**Row-Wise Parameter Binding**

> In row-wise binding, the application defines a structure that contains parameter and length/indicator buffers for each parameter to be bound.
>
> To use row-wise binding, the application performs the following steps:
>
> 1. Defines a structure to hold a single set of parameters (including both parameter and length/indicator buffers) and allocates an array of these structures.
>
>    Note
>
>    If the application writes directly to descriptors when row-wise binding is used, separate fields can be used for length and indicator data.
> 2. Sets the SQL_ATTR_PARAM_BIND_TYPE statement attribute to the size of the structure that contains a single set of parameters or to the size of an instance of a buffer into which the parameters will be bound. The length must include space for all the bound parameters, and any padding of the structure or buffer, to make sure that when the address of a bound parameter is incremented with the specified length, the result will point to the beginning of the same parameter in the next row. When you use the *sizeof* operator in ANSI C, this behavior is guaranteed.
> 3. Calls **SQLBindParameter** with the following arguments for each parameter to be bound:
>
>    - *ValueType* is the type of the parameter buffer member to be bound to the column.
>    - *ParameterType* is the SQL type of the parameter.
>    - *ParameterValuePtr* is the address of the parameter buffer member in the first array element.
>    - *BufferLength* is the size of the parameter buffer member.
>    - *StrLen_or_IndPtr* is the address of the length/indicator member to be bound.
>
> For more information about how this information is used, see "*ParameterValuePtr* Argument," later in this section. For more information about row-wise binding of parameters, see the [Binding Arrays of Parameters](../develop-app/binding-arrays-of-parameters).

**Error Information**

> If a driver does not implement parameter arrays as batches (the SQL_PARAM_ARRAY_ROW_COUNTS option is equal to SQL_PARC_NO_BATCH), error situations are handled as if one statement were executed. If the driver does implement parameter arrays as batches, an application can use the SQL_DESC_ARRAY_STATUS_PTR header field of the IPD to determine which parameter of a SQL statement or which parameter in an array of parameters caused **SQLExecDirect** or **SQLExecute** to return an error. This field contains status information for each row of parameter values. If the field indicates that an error has occurred, fields in the diagnostic data structure will indicate the row and parameter number of the parameter that failed. The number of elements in the array will be defined by the SQL_DESC_ARRAY_SIZE header field in the APD, which can be set by the SQL_ATTR_PARAMSET_SIZE statement attribute.
>
> Note
>
> The SQL_DESC_ARRAY_STATUS_PTR header field in the APD is used to ignore parameters. For more information about ignoring parameters, see the next section, "Ignoring a Set of Parameters."
>
> When **SQLExecute** or **SQLExecDirect** returns SQL_ERROR, the elements in the array pointed to by the SQL_DESC_ARRAY_STATUS_PTR field in the IPD will contain SQL_PARAM_ERROR, SQL_PARAM_SUCCESS, SQL_PARAM_SUCCESS_WITH_INFO, SQL_PARAM_UNUSED, or SQL_PARAM_DIAG_UNAVAILABLE.
>
> For each element in this array, the diagnostic data structure contains one or more status records. The SQL_DIAG_ROW_NUMBER field of the structure indicates the row number of the parameter values that caused the error. If it is possible to determine the particular parameter in a row of parameters that caused the error, the parameter number will be entered in the SQL_DIAG_COLUMN_NUMBER field.
>
> SQL_PARAM_UNUSED is entered when a parameter has not been used because an error occurred in an earlier parameter that forced **SQLExecute** or **SQLExecDirect** to abort. For example, if there are 50 parameters and an error occurred while executing the fortieth set of parameters that caused **SQLExecute** or **SQLExecDirect** to abort, then SQL_PARAM_UNUSED is entered in the status array for parameters 41 through 50.
>
> SQL_PARAM_DIAG_UNAVAILABLE is entered when the driver treats arrays of parameters as a monolithic unit, so it does not generate this individual parameter level of error information.
>
> Some errors in the processing of a single set of parameters cause processing of the subsequent sets of parameters in the array to stop. Other errors do not affect the processing of subsequent parameters. Which errors will stop processing is driver-defined. If processing is not stopped, all parameters in the array are processed, SQL_SUCCESS_WITH_INFO is returned as a result of the error, and the buffer defined by SQL_ATTR_PARAMS_PROCESSED_PTR is set to the total number of sets of parameters processed (as defined by the SQL_ATTR_PARAMSET_SIZE statement attribute), which includes error sets.
>
> Caution
>
> ODBC behavior when an error occurs in the processing of an array of parameters is different in ODBC 3.*x* than it was in ODBC 2.*x*. In ODBC 2.*x*, the function returned SQL_ERROR and processing ceased. The buffer pointed to by the *pirow* argument of **SQLParamOptions** contained the number of the error row. In ODBC 3.*x*, the function returns SQL_SUCCESS_WITH_INFO and processing may either stop or continue. If it continues, the buffer specified by SQL_ATTR_PARAMS_PROCESSED_PTR will be set to the value of all parameters processed, including those that resulted in an error. This change in behavior may cause problems for existing applications.
>
> When **SQLExecute** or **SQLExecDirect** returns before completing the processing of all parameter sets in a parameter array, such as when SQL_ERROR or SQL_NEED_DATA is returned, the status array contains statuses for those parameters that have already been processed. The location pointed to by the SQL_DESC_ROWS_PROCESSED_PTR field in the IPD contains the row number in the parameter array that caused the SQL_ERROR or SQL_NEED_DATA error code. When an array of parameters is sent to a SELECT statement, the availability of status array values is driver-defined; they may be available after the statement has been executed or as result sets are fetched.

**Ignoring a Set of Parameters**

> The SQL_DESC_ARRAY_STATUS_PTR field of the APD (as set by the SQL_ATTR_PARAM_STATUS_PTR statement attribute) can be used to indicate that a set of bound parameters in a SQL statement should be ignored. To direct the driver to ignore one or more sets of parameters during execution, an application should follow these steps:
>
> 1. Call **SQLSetDescField** to set the SQL_DESC_ARRAY_STATUS_PTR header field of the APD to point to an array of SQLUSMALLINT values to contain status information. This field can also be set by calling **SQLSetStmtAttr** with an *Attribute* of SQL_ATTR_PARAM_OPERATION_PTR, which allows an application to set the field without obtaining a descriptor handle.
> 2. Set each element of the array defined by the SQL_DESC_ARRAY_STATUS_PTR field of the APD to one of two values:
>
>    - SQL_PARAM_IGNORE, to indicate that the row is excluded from statement execution.
>    - SQL_PARAM_PROCEED, to indicate that the row is included in statement execution.
> 3. Call **SQLExecDirect** or **SQLExecute** to execute the prepared statement.
>
> The following rules apply to the array defined by the SQL_DESC_ARRAY_STATUS_PTR field of the APD:
>
> - The pointer is set to null by default.
> - If the pointer is null, all sets of parameters are used, as if all elements were set to SQL_ROW_PROCEED.
> - Setting an element to SQL_PARAM_PROCEED does not guarantee that the operation will use that particular set of parameters.
> - SQL_PARAM_PROCEED is defined as 0 in the header file.
>
> An application can set the SQL_DESC_ARRAY_STATUS_PTR field in the APD to point to the same array as that pointed to by the SQL_DESC_ARRAY_STATUS_PTR field in the IRD. This is useful when binding parameters to row data. Parameters can then be ignored according to the status of the row data. In addition to SQL_PARAM_IGNORE, the following codes cause a parameter in a SQL statement to be ignored: SQL_ROW_DELETED, SQL_ROW_UPDATED, and SQL_ROW_ERROR. In addition to SQL_PARAM_PROCEED, the following codes cause a SQL statement to proceed: SQL_ROW_SUCCESS, SQL_ROW_SUCCESS_WITH_INFO, and SQL_ROW_ADDED.

**Rebinding with Offsets**

> Rebinding of parameters is especially useful when an application has a buffer area setup that can contain many parameters but a call to **SQLExecDirect** or **SQLExecute** uses only a few of the parameters. The remaining space in the buffer area can be used for the next set of parameters by modifying the existing binding by an offset.
>
> The SQL_DESC_BIND_OFFSET_PTR header field in the APD points to the binding offset. If the field is non-null, the driver dereferences the pointer and, if none of the values in the SQL_DESC_DATA_PTR, SQL_DESC_INDICATOR_PTR, and SQL_DESC_OCTET_LENGTH_PTR fields is a null pointer, adds the dereferenced value to those fields in the descriptor records at execution time. The new pointer values are used when the SQL statements are executed. The offset remains valid after rebinding. Because SQL_DESC_BIND_OFFSET_PTR is a pointer to the offset rather than the offset itself, an application can change the offset directly, without having to call [SQLSetDescField](sqlsetdescfield-function) or [SQLSetDescRec](sqlsetdescrec-function) to change the descriptor field. The pointer is set to null by default. The SQL_DESC_BIND_OFFSET_PTR field of the ARD can be set by a call to [SQLSetDescField](sqlsetdescfield-function) or by a call to [SQLSetStmtAttr](sqlsetstmtattr-function) with an *fAttribute* of SQL_ATTR_PARAM_BIND_OFFSET_PTR.
>
> The binding offset is always added directly to the values in the SQL_DESC_DATA_PTR, SQL_DESC_INDICATOR_PTR, and SQL_DESC_OCTET_LENGTH_PTR fields. If the offset is changed to a different value, the new value is still added directly to the value in each descriptor field. The new offset is not added to the sum of the field value and any earlier offsets.

### Parameter arrays — SQLGetDiagField

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagfield-function?view=sql-server-ver17.

**Returns**

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_INVALID_HANDLE, or SQL_NO_DATA.

**Diagnostics**

> **SQLGetDiagField** does not post diagnostic records for itself. It uses the following return values to report the outcome of its own execution:
>
> - SQL_SUCCESS: The function successfully returned diagnostic information.
> - SQL_SUCCESS_WITH_INFO: \**DiagInfoPtr* was too small to hold the requested diagnostic field. Therefore, the data in the diagnostic field was truncated. To determine that a truncation occurred, the application must compare *BufferLength* to the actual number of bytes available, which is written to \**StringLengthPtr*.
> - SQL_INVALID_HANDLE: The handle indicated by *HandleType* and *Handle* was not a valid handle.
> - SQL_ERROR: One of the following occurred:
>
>     - *The DiagIdentifier* argument was not one of the valid values.
>     - *The DiagIdentifier* argument was SQL_DIAG_CURSOR_ROW_COUNT, SQL_DIAG_DYNAMIC_FUNCTION, SQL_DIAG_DYNAMIC_FUNCTION_CODE, or SQL_DIAG_ROW_COUNT, but *Handle* was not a statement handle. (The Driver Manager returns this diagnostic.)
>     - *The RecNumber* argument was negative or 0 when *DiagIdentifier* indicated a field from a diagnostic record. *RecNumber* is ignored for header fields.
>     - The value requested was a character string and *BufferLength* was less than zero.
>     - When using asynchronous notification, the asynchronous operation on the handle was not complete.
> - SQL_NO_DATA: *RecNumber* was greater than the number of diagnostic records that existed for the handle specified in *Handle.* The function also returns SQL_NO_DATA for any positive *RecNumber* if there are no diagnostic records for *Handle*.

**Header Fields** (row-count fields)

| DiagIdentifier | Return type | Returns |
| --- | --- | --- |
| SQL_DIAG_CURSOR_ROW_COUNT | SQLLEN | This field contains the count of rows in the cursor. Its semantics depend on the **SQLGetInfo** information types SQL_DYNAMIC_CURSOR_ATTRIBUTES2, SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2, SQL_KEYSET_CURSOR_ATTRIBUTES2, and SQL_STATIC_CURSOR_ATTRIBUTES2, which indicate which row counts are available for each cursor type (in the SQL_CA2_CRC_EXACT and SQL_CA2_CRC_APPROXIMATE bits). The contents of this field are defined only for statement handles and only after **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** has been called. Calling **SQLGetDiagField** with a *DiagIdentifier* of SQL_DIAG_CURSOR_ROW_COUNT on other than a statement handle will return SQL_ERROR. |
| SQL_DIAG_NUMBER | SQLINTEGER | The number of status records that are available for the specified handle. |
| SQL_DIAG_RETURNCODE | SQLRETURN | Return code returned by the function. For a list of return codes, see [Return Codes](../develop-app/return-codes-odbc). The driver does not have to implement SQL_DIAG_RETURNCODE; it is always implemented by the Driver Manager. If no function has yet been called on the *Handle*, SQL_SUCCESS will be returned for SQL_DIAG_RETURNCODE. |
| SQL_DIAG_ROW_COUNT | SQLLEN | The number of rows affected by an insert, delete, or update performed by **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos**. It is driver-defined after a *cursor specification* has been executed. The contents of this field are defined only for statement handles. Calling **SQLGetDiagField** with a *DiagIdentifier* of SQL_DIAG_ROW_COUNT on other than a statement handle will return SQL_ERROR. The data in this field is also returned in the *RowCountPtr* argument of **SQLRowCount**. The data in this field is reset after every nondiagnostic function call, whereas the row count returned by **SQLRowCount** remains the same until the statement is set back to the prepared or allocated state. |

**Record Fields** (row/column association)

| DiagIdentifier | Return type | Returns |
| --- | --- | --- |
| SQL_DIAG_CLASS_ORIGIN | SQLCHAR * | A string that indicates the document that defines the class portion of the SQLSTATE value in this record. Its value is "ISO 9075" for all SQLSTATEs defined by Open Group and ISO call-level interface. For ODBC-specific SQLSTATEs (all those whose SQLSTATE class is "IM"), its value is "ODBC 3.0". |
| SQL_DIAG_COLUMN_NUMBER | SQLINTEGER | If the SQL_DIAG_ROW_NUMBER field is a valid row number in a rowset or a set of parameters, this field contains the value that represents the column number in the result set or the parameter number in the set of parameters. Result set column numbers always start at 1; if this status record pertains to a bookmark column, the field can be zero. Parameter numbers start at 1. It has the value SQL_NO_COLUMN_NUMBER if the status record is not associated with a column number or parameter number. If the driver cannot determine the column number or parameter number that this record is associated with, this field has the value SQL_COLUMN_NUMBER_UNKNOWN. The contents of this field are defined only for statement handles. |
| SQL_DIAG_MESSAGE_TEXT | SQLCHAR * | An informational message on the error or warning. This field is formatted as described in [Diagnostic Messages](../develop-app/diagnostic-messages). There is no maximum length to the diagnostic message text. |
| SQL_DIAG_NATIVE | SQLINTEGER | A driver/data source-specific native error code. If there is no native error code, the driver returns 0. |
| SQL_DIAG_ROW_NUMBER | SQLLEN | This field contains the row number in the rowset, or the parameter number in the set of parameters, with which the status record is associated. Row numbers and parameter numbers start with 1. This field has the value SQL_NO_ROW_NUMBER if this status record is not associated with a row number or parameter number. If the driver cannot determine the row number or parameter number that this record is associated with, this field has the value SQL_ROW_NUMBER_UNKNOWN. The contents of this field are defined only for statement handles. |
| SQL_DIAG_SQLSTATE | SQLCHAR * | A five-character SQLSTATE diagnostic code. For more information, see [SQLSTATEs](../develop-app/sqlstates). |

**Sequence of Status Records**

> If there are two or more status records, the sequence of the records is determined first by row number. The following rules apply to determining the sequence of diagnostic records by row:
>
> - Records that do not correspond to any row appear in front of records that correspond to a particular row, because SQL_NO_ROW_NUMBER is defined to be -1.
> - Records for which the row number is unknown appear in front of all other records, because SQL_ROW_NUMBER_UNKNOWN is defined to be -2.
> - For all records that pertain to specific rows, records are sorted by the value in the SQL_DIAG_ROW_NUMBER field. All errors and warnings of the first row affected are listed, and then all errors and warnings of the next row affected, and so on.

### Parameter arrays — SQLMoreResults

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlmoreresults-function?view=sql-server-ver17.

**Returns**

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_NO_DATA, SQL_ERROR, SQL_INVALID_HANDLE, OR SQL_PARAM_DATA_AVAILABLE.

**SQLSTATE rows applicable to parameter arrays**

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S02 | Option value has changed | The value of a statement attribute changed as the batch was being processed. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLMoreResults** function was called. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |

**Comments** (parameter arrays and row counts)

> **SELECT** statements return result sets. **UPDATE**, **INSERT**, and **DELETE** statements return a count of affected rows. If any of these statements are batched, submitted with arrays of parameters (numbered in increasing parameter order, in the order that they appear in the batch), or in procedures, they can return multiple result sets or row counts. For information about batches of statements and arrays of parameters, see [Batches of SQL Statements](../develop-app/batches-of-sql-statements) and [Arrays of Parameter Values](../develop-app/arrays-of-parameter-values).
>
> After executing the batch, the application is positioned on the first result set. The application can call **SQLBindCol**, **SQLBulkOperations**, **SQLFetch**, **SQLGetData**, **SQLFetchScroll**, **SQLSetPos**, and all the metadata functions, on the first or any subsequent result sets, just as it would if there were just a single result set. Once it is done with the first result set, the application calls **SQLMoreResults** to move to the next result set. If another result set or count is available, **SQLMoreResults** returns SQL_SUCCESS and initializes the result set or count for additional processing. If any row count-generating statements appear in between result set-generating statements, they can be stepped over by calling **SQLMoreResults**. After calling **SQLMoreResults** for **UPDATE**, **INSERT**, or **DELETE** statements, an application can call **SQLRowCount**.
>
> If there was a current result set with unfetched rows, **SQLMoreResults** discards that result set and makes the next result set or count available. If all results have been processed, **SQLMoreResults** returns SQL_NO_DATA. For some drivers, output parameters and return values are not available until all result sets and row counts have been processed. For such drivers, output parameters and return values become available when **SQLMoreResults** returns SQL_NO_DATA.
>
> Calling **SQLCloseCursor**, or **SQLFreeStmt** with an *Option* of SQL_CLOSE, discards all the result sets and row counts that were available as a result of the execution of the batch. The statement handle returns to either the allocated or prepared state.
>
> If a searched update, insert, or delete statement in a batch of statements does not affect any rows at the data source, **SQLMoreResults** returns SQL_SUCCESS. This is different from the case of a searched update, insert, or delete statement that is executed through **SQLExecDirect**, **SQLExecute**, or **SQLParamData**, which returns SQL_NO_DATA if it does not affect any rows at the data source. If an application calls **SQLRowCount** to retrieve the row count after a call to **SQLMoreResults** has not affected any rows, **SQLRowCount** will return SQL_NO_DATA.

**Availability of Row Counts**

> When a batch contains multiple consecutive row count-generating statements, it is possible that these row counts are rolled up into just one row count. For example, if a batch has five insert statements, then certain data sources are capable of returning five individual row counts. Certain other data sources return only one row count that represents the sum of the five individual row counts.
>
> When a batch contains a combination of result set-generating and row count-generating statements, row counts may or may not be available at all. The behavior of the driver with respect to the availability of row counts is enumerated in the SQL_BATCH_ROW_COUNT information type available through a call to **SQLGetInfo**.

### Parameter arrays — Using Arrays of Parameters

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/using-arrays-of-parameters?view=sql-server-ver17.

> To use arrays of parameters, the application calls **SQLSetStmtAttr** with an *Attribute* argument of SQL_ATTR_PARAMSET_SIZE to specify the number of sets of parameters. It calls **SQLSetStmtAttr** with an *Attribute* argument of SQL_ATTR_PARAMS_PROCESSED_PTR to specify the address of a variable in which the driver can return the number of sets of parameters processed, including error sets. It calls **SQLSetStmtAttr** with an *Attribute* argument of SQL_ATTR_PARAM_STATUS_PTR to point to an array in which to return status information for each row of parameter values. The driver stores these addresses in the structure it maintains for the statement.
>
> Note
>
> In ODBC 2.*x*, **SQLParamOptions** was called to specify multiple values for a parameter. In ODBC 3.*x*, the call to **SQLParamOptions** has been replaced by calls to **SQLSetStmtAttr** to set the SQL_ATTR_PARAMSET_SIZE and SQL_ATTR_PARAMS_PROCESSED_ARRAY attributes.
>
> Before executing the statement, the application sets the value of each element of each bound array. When the statement is executed, the driver uses the information it stored to retrieve the parameter values and send them to the data source; if possible, the driver should send these values as arrays. Although the use of arrays of parameters is best implemented by executing the SQL statement with all of the parameters in the array with a single call to the data source, this capability is not widely available in DBMSs today. However, drivers can simulate it by executing a SQL statement multiple times, each with a single set of parameters.
>
> Before an application uses arrays of parameters, it must be sure that they are supported by the drivers used by the application. There are two ways to do this:
>
> - Use only drivers known to support arrays of parameters. The application can hard-code the names of these drivers, or the user can be instructed to use only these drivers. Custom applications and vertical applications commonly use a limited set of drivers.
> - Check for support of arrays of parameters at run time. A driver supports arrays of parameters if it is possible to set the SQL_ATTR_PARAMSET_SIZE statement attribute to a value greater than 1. Generic applications and vertical applications commonly check for support of arrays of parameters at run time.
>
> The availability of row counts and result sets in parameterized execution can be determined by calling **SQLGetInfo** with the SQL_PARAM_ARRAY_ROW_COUNTS and SQL_PARAM_ARRAY_SELECTS options. For **INSERT**, **UPDATE**, and **DELETE** statements, the SQL_PARAM_ARRAY_ROW_COUNTS option indicates whether individual row counts (one for each parameter set) are available (SQL_PARC_BATCH) or whether row counts are rolled up into one (SQL_PARC_NO_BATCH). For **SELECT** statements, the SQL_PARAM_ARRAY_SELECTS option indicates whether a result set is available for each set of parameters (SQL_PAS_BATCH) or whether only one result set is available (SQL_PAS_NO_BATCH). If the driver does not allow result set-generating statements to be executed with an array of parameters, SQL_PARAM_ARRAY_SELECTS returns SQL_PAS_NO_SELECT. It is data source-specific whether arrays of parameters can be used with other types of statements, especially because the use of parameters in these statements would be data source-specific and would not follow ODBC SQL grammar.
>
> The array pointed to by the SQL_ATTR_PARAM_OPERATION_PTR statement attribute can be used to ignore rows of parameters. If an element of the array is set to SQL_PARAM_IGNORE, the set of parameters corresponding to that element is excluded from the **SQLExecute** or **SQLExecDirect** call. The array pointed to by the SQL_ATTR_PARAM_OPERATION_PTR attribute is allocated and filled in by the application and read by the driver. If fetched rows are used as input parameters, the values of the row status array can be used in the parameter operation array.

**Error Processing**

> If an error occurs while executing the statement, the execution function returns an error and sets the row number variable to the number of the row containing the error. It is data source-specific whether all rows except the error set are executed or whether all rows before (but not after) the error set are executed. Because it processes sets of parameters, the driver sets the buffer specified by the SQL_ATTR_PARAMS_PROCESSED_PTR statement attribute to the number of the row currently being processed. If all sets except the error set are executed, the driver sets this buffer to SQL_ATTR_PARAMSET_SIZE after all rows are processed.
>
> If the SQL_ATTR_PARAM_STATUS_PTR statement attribute has been set, **SQLExecute** or **SQLExecDirect** returns the *parameter status array,* which provides the status of each set of parameters. The parameter status array is allocated by the application and filled in by the driver. Its elements indicate whether the SQL statement was executed successfully for the row of parameters or whether an error occurred while processing the set of parameters. If an error occurred, the driver sets the corresponding value in the parameter status array to SQL_PARAM_ERROR and returns SQL_SUCCESS_WITH_INFO. The application can check the status array to determine which rows were processed. Using the row number, the application can often correct the error and resume processing.
>
> How the parameter status array is used is determined by the SQL_PARAM_ARRAY_ROW_COUNTS and SQL_PARAM_ARRAY_SELECTS options returned by a call to **SQLGetInfo**. For **INSERT**, **UPDATE**, and **DELETE** statements, the parameter status array is filled in with status information if SQL_PARC_BATCH is returned for SQL_PARAM_ARRAY_ROW_COUNTS, but not if SQL_PARC_NO_BATCH is returned. For **SELECT** statements, the parameter status array is filled in if SQL_PAS_BATCH is returned for SQL_PARAM_ARRAY_SELECT, but not if SQL_PAS_NO_BATCH or SQL_PAS_NO_SELECT is returned.

**Data-at-Execution Parameters**

> If any of the values in the length/indicator array are SQL_DATA_AT_EXEC or the result of the SQL_LEN_DATA_AT_EXEC(*length*) macro, the data for those values is sent with **SQLPutData** in the usual way. The following aspects of this process bear special comment because they are not readily obvious:
>
> - When the driver returns SQL_NEED_DATA, it must set the address of the row number variable to the row for which it needs data. As in the single-valued case, the application cannot make any assumptions about the order in which the driver will request parameter values within a single set of parameters. If an error occurs in the execution of a data-at-execution parameter, the buffer specified by the SQL_ATTR_PARAMS_PROCESSED_PTR statement attribute is set to the number of the row on which the error occurred, the status for the row in the row status array specified by the SQL_ATTR_PARAM_STATUS_PTR statement attribute is set to SQL_PARAM_ERROR, and the call to **SQLExecute**, **SQLExecDirect**, **SQLParamData**, or **SQLPutData** returns SQL_ERROR. The contents of this buffer are undefined if **SQLExecute**, **SQLExecDirect**, or **SQLParamData** return SQL_STILL_EXECUTING.
> - Because the driver does not interpret the value in the *ParameterValuePtr* argument of **SQLBindParameter** for data-at-execution parameters, if the application provides a pointer to an array, **SQLParamData** does not extract and return an element of this array to the application. Instead, it returns the scalar value the application had supplied. This means the value returned by **SQLParamData** is not sufficient to specify the parameter for which the application needs to send data; the application also needs to consider the current row number.
>
>     When only some of the elements of an array of parameters are data-at-execution parameters, the application must pass the address of an array in *ParameterValuePtr* that contains elements for all the parameters. This array is interpreted normally for the parameters that are not data-at-execution parameters. For the data-at-execution parameters, the value that **SQLParamData** provides to the application, which normally could be used to identify the data that the driver is requesting on this occasion, is always the address of the array.

## Scope of this slice

`SQLBindParameter` is host-local APD state and sends nothing to the sidecar at
bind time. `SQLExecDirect` and `SQLExecute` snapshot the bindings, convert each
C value to the bound SQL type, and send `repeated Parameter { number, sql_type,
value }` with the request (ADR 0004); the mock and the three CSV samples
substitute each `?` marker with the value's SQL literal. The input-conversion
slice adds the character (`SQL_C_CHAR`/`SQL_C_WCHAR`) to exact-numeric
(`SQL_DECIMAL`/`SQL_NUMERIC`) and character to timestamp
(`SQL_TIMESTAMP`/`SQL_TYPE_TIMESTAMP`) input conversions; the frozen matrix
later widened this to the implemented pairs under "Frozen C-to-SQL
input-conversion matrix", with the remaining D3-deferred pair named there. A
data-at-execution bind is accepted and executes through the exported
`SQLParamData`/`SQLPutData` (`SQL_NEED_DATA`). The output-parameter
write-back is described under "Output and input/output parameter write-back
(this slice)". The descriptor-reporting slice freezes the APD/ARD/IPD datetime
fields under "Resolved descriptor-reporting rules" and closes
`DEF-2026-12-15-the-apd-reports-the-concise-type-for-sql`; it is host-local and
adds no capture. See "Conflicts / pending".

The parameter-capture slice adds the `SQLBindParameter` wrapper constants and
the `ScenarioContext.BindParameter` arguments the captured scenarios need, appends
22 scenarios to `tools/sqlserver-baseline/Scenarios/BindScenarios.cs`, and
regenerates `test-data/expected/function-baselines.json` against SQL Server
2022 through the legacy `SQLSRV32` driver (`capturedWith` records the detected
driver). The capture is the oracle only where the reference is silent or
driver-defined; a capture that contradicts the reference is a documented
deviation, never the host expectation.

The parameter-array slice (ADR 0029) moves the six `SQL_ATTR_PARAM*`
attributes to host-owned APD/IPD header state, adds the capability-gated
`Parameter.values`/`OperationResponse.parameter_rows` wire shape, and pins the
status/processed/operation arrays, per-row diagnostics, per-set results and
row counts through the batch queue, per-set output-parameter write-back,
data-at-execution with arrays, and the `SQLGetInfo`
`SQL_PARAM_ARRAY_ROW_COUNTS`/`SQL_PARAM_ARRAY_SELECTS` values. It is spec-only
in this fixture commit: no SQL Server capture, no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` entry, and no baseline change. See "Parameter arrays and
multi-row execute (ADR 0029)".

### Resolved input-conversion rules

These rules follow the digest above. The conversion is host-local and runs
before the execute request is built, so a rejected parameter sends no frame.

- The character buffer is decoded from `SQL_C_CHAR` (active code page) or
  `SQL_C_WCHAR` (UTF-16LE); the length indicator is bytes for both.
- Leading and trailing blanks are removed before parsing ("When character C
  data is converted to numeric, date, time, or timestamp SQL data, leading and
  trailing blanks are ignored").
- Exact numeric (`SQL_DECIMAL`, `SQL_NUMERIC`): a *numeric-literal* from the
  grammar above is accepted, including a sign, a decimal point, a leading
  period (`.5`), a bare trailing period (`5.`), and an
  *approximate-numeric-literal* (`mantissa E exponent`, for example `1.5E2`).
  The value is scaled by the binding's `DecimalDigits` (`SQL_DESC_SCALE`) and
  must fit the binding's `ColumnSize` (`SQL_DESC_PRECISION`). Truncation of
  fractional digits is `22001`, and loss of whole digits is `22001` too: the
  C to SQL: Character table is the function-specific `SQLBindParameter`
  contract and puts `SQL_DECIMAL`/`SQL_NUMERIC` in the same row as
  `SQL_TINYINT`..`SQL_BIGINT` (the conflicting Rules for Conversions and Data
  Conversion Examples sources are recorded in "Conflicts / pending" and are not
  followed). `22003` is reserved for a value outside the driver's representable
  numeric domain (an unscaled overflow, for example a 39-digit value), not for
  a value that merely exceeds the bound precision. Text that is not a numeric
  literal is `22018`.
- Timestamp (`SQL_TYPE_TIMESTAMP` and the ODBC 2.x concise `SQL_TIMESTAMP`):
  an ODBC-timestamp-literal (`yyyy-mm-dd hh:mm:ss[.f...]`), an
  ODBC-date-literal (`yyyy-mm-dd`, time set to zero), and an ODBC-time-literal
  (`hh:mm:ss[.f...]`, date set to the current date) are accepted. Fractional
  seconds beyond the binding's `DecimalDigits` (the timestamp precision) are
  `22008`. Text that is not a valid literal, including an invalid calendar
  field, is `22018`: the character table gives no separate calendar SQLSTATE
  for a character source (the `22007` rows describe the
  `SQL_C_TYPE_TIMESTAMP` structure path).

### Resolved descriptor-reporting rules

These rules follow the descriptor digest above and close
`DEF-2026-12-15-the-apd-reports-the-concise-type-for-sql`. The fix is
host-local descriptor reporting: no wire change, no SQL Server capture, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no baseline change, and no
`PENDING_REPLAY` entry.

- **APD (`SQLBindParameter` `ValueType`).** For a datetime C type, record
  `ParameterNumber` of the APD reports `SQL_DESC_TYPE` = `SQL_DATETIME` (9),
  `SQL_DESC_CONCISE_TYPE` = the concise C type, and
  `SQL_DESC_DATETIME_INTERVAL_CODE` = `SQL_CODE_DATE` (1), `SQL_CODE_TIME` (2),
  or `SQL_CODE_TIMESTAMP` (3). This applies to both identifier families:
  `SQL_C_TYPE_DATE`/`SQL_C_TYPE_TIME`/`SQL_C_TYPE_TIMESTAMP` (91/92/93) and
  `SQL_C_DATE`/`SQL_C_TIME`/`SQL_C_TIMESTAMP` (9/10/11). The APD
  `SQL_DESC_OCTET_LENGTH` stays 6/6/16 for the three C types.
- **IPD (`SQLBindParameter` `ParameterType`).** For a datetime SQL type, record
  `ParameterNumber` of the IPD reports the same three fields:
  `SQL_DESC_TYPE` = `SQL_DATETIME` (9), `SQL_DESC_CONCISE_TYPE` = the concise
  SQL type, and `SQL_DESC_DATETIME_INTERVAL_CODE` = 1/2/3. This applies to
  `SQL_TYPE_DATE`/`SQL_TYPE_TIME`/`SQL_TYPE_TIMESTAMP` (91/92/93) and
  `SQL_DATE`/`SQL_TIME`/`SQL_TIMESTAMP` (9/10/11).
- **ARD (`SQLBindCol` `TargetType`).** For a datetime concise C target, record
  `ColumnNumber` of the ARD reports the same three fields:
  `SQL_DESC_TYPE` = `SQL_DATETIME` (9), `SQL_DESC_CONCISE_TYPE` = the concise C
  type, and `SQL_DESC_DATETIME_INTERVAL_CODE` = 1/2/3, for both 91/92/93 and
  9/10/11. The ARD `SQL_DESC_OCTET_LENGTH` stays 6/6/16.
- **`SQLGetDescField`/`SQLGetDescFieldW` and `SQLGetDescRec`/`SQLGetDescRecW`.**
  Both entrypoint widths report the fields above on the APD, ARD, and IPD.
  `SQLGetDescRec`/`SQLGetDescRecW` report `TypePtr` = `SQL_DESC_TYPE` =
  `SQL_DATETIME` (9) and `SubTypePtr` = `SQL_DESC_DATETIME_INTERVAL_CODE` =
  1/2/3; `LengthPtr` is `SQL_DESC_OCTET_LENGTH` (6/6/16 on the APD and ARD).
  The IPD `LengthPtr` is not asserted: the reference defines
  `SQL_DESC_OCTET_LENGTH` for APDs only for output or input/output parameters,
  and the host's IPD record carries no application buffer length.
- **Non-datetime types are unchanged.** A non-datetime concise type keeps
  `SQL_DESC_TYPE` equal to the concise type and
  `SQL_DESC_DATETIME_INTERVAL_CODE` = 0.
- **The value 10 is both `SQL_INTERVAL` (verbose) and `SQL_TIME`/`SQL_C_TIME`
  (concise).** The rule is by argument position and concise type: a concise 10
  is time with subcode 2, while the verbose `SQL_INTERVAL` (10) with a subcode
  remains an interval. The implementation extends `ColumnFamily::of`,
  `derived_datetime_interval_code`, and `descriptor_numeric` in
  `sdk/src/odbc/descriptor/` to recognize both datetime identifier families
  without changing the interval mapping.
- **No capture.** The reference decides every field; the capture is silent on
  descriptor fields. The harness tests are direct SDK conformance tests in
  `test-harness/tests/statement_descriptor.rs`; the coder adds the matching
  unit/ABI tests and the implementation in `sdk/`.

### Reference digest — IPD descriptor mapping

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17.

**ValueType Argument** (interval and `SQL_C_NUMERIC` paragraphs):

> If the *ValueType* argument is one of the interval data types, the
> SQL_DESC_TYPE field of the *ParameterNumber* record of the APD is set to
> SQL_INTERVAL, the SQL_DESC_CONCISE_TYPE field of the APD is set to the
> concise interval data type, and the SQL_DESC_DATETIME_INTERVAL_CODE field of
> the *ParameterNumber* record is set to a subcode for the specific interval
> data type. (See Appendix D: Data Types.) The default interval leading
> precision (2) and default interval seconds precision (6), as set in the
> SQL_DESC_DATETIME_INTERVAL_PRECISION and SQL_DESC_PRECISION fields of the
> APD, respectively, are used for the data. If either default precision is not
> appropriate, the application should explicitly set the descriptor field by a
> call to **SQLSetDescField** or **SQLSetDescRec**.
>
> If the *ValueType* argument is an SQL_C_NUMERIC data type, the default
> precision (which is driver-defined) and the default scale (0), as set in the
> SQL_DESC_PRECISION and SQL_DESC_SCALE fields of the APD, are used for the
> data. If the default precision or scale is not appropriate, the application
> should explicitly set the descriptor field by a call to **SQLSetDescField**
> or **SQLSetDescRec**.

**ParameterType Argument** (interval and `SQL_NUMERIC` paragraphs):

> If *ParameterType* is one of the interval identifiers, the SQL_DESC_TYPE
> field of the IPD is set to SQL_INTERVAL, the SQL_DESC_CONCISE_TYPE field of
> the IPD is set to the concise SQL interval data type, and the
> SQL_DESC_DATETIME_INTERVAL_CODE field of the IPD is set to the appropriate
> interval subcode. The SQL_DESC_DATETIME_INTERVAL_PRECISION field of the IPD
> is set to the interval leading precision, and the SQL_DESC_PRECISION field
> is set to the interval seconds precision, if applicable. If the default
> value of SQL_DESC_DATETIME_INTERVAL_PRECISION or SQL_DESC_PRECISION is not
> appropriate, the application should explicitly set it by calling
> **SQLSetDescField**. For more information about any of these fields, see
> SQLSetDescField.
>
> If the *ValueType* argument is a SQL_NUMERIC data type, the default
> precision (which is driver-defined) and the default scale (0), as set in the
> SQL_DESC_PRECISION and SQL_DESC_SCALE fields of the IPD, are used for the
> data. If the default precision or scale is not appropriate, the application
> should explicitly set the descriptor field by a call to **SQLSetDescField**
> or **SQLSetDescRec**.

**ColumnSize Argument**:

> The *ColumnSize* argument specifies the size of the column or expression
> that corresponds to the parameter marker, the length of that data, or both.
> This argument sets different fields of the IPD, depending on the SQL data
> type (the *ParameterType* argument). The following rules apply to this
> mapping:
>
> - If *ParameterType* is SQL_CHAR, SQL_VARCHAR, SQL_LONGVARCHAR, SQL_BINARY,
>   SQL_VARBINARY, SQL_LONGVARBINARY, or one of the concise SQL datetime or
>   interval data types, the SQL_DESC_LENGTH field of the IPD is set to the
>   value of *ColumnSize*. (For more information, see the Column Size, Decimal
>   Digits, Transfer Octet Length, and Display Size section in Appendix D: Data
>   Types.)
> - If *ParameterType* is SQL_DECIMAL, SQL_NUMERIC, SQL_FLOAT, SQL_REAL, or
>   SQL_DOUBLE, the SQL_DESC_PRECISION field of the IPD is set to the value of
>   *ColumnSize*.
> - For other data types, the *ColumnSize* argument is ignored.

**DecimalDigits Argument**:

> If *ParameterType* is SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP,
> SQL_INTERVAL_SECOND, SQL_INTERVAL_DAY_TO_SECOND,
> SQL_INTERVAL_HOUR_TO_SECOND, or SQL_INTERVAL_MINUTE_TO_SECOND, the
> SQL_DESC_PRECISION field of the IPD is set to *DecimalDigits*. If
> *ParameterType* is SQL_NUMERIC or SQL_DECIMAL, the SQL_DESC_SCALE field of
> the IPD is set to *DecimalDigits*. For all other data types, the
> *DecimalDigits* argument is ignored.

**BufferLength Argument**:

> For character and binary C data, the *BufferLength* argument specifies the
> length of the \**ParameterValuePtr* buffer (if it is a single element) or the
> length of an element in the \**ParameterValuePtr* array (if the value in the
> SQL_ATTR_PARAMSET_SIZE statement attribute is greater than 1). This argument
> sets the SQL_DESC_OCTET_LENGTH record field of the APD. If the application
> specifies multiple values, *BufferLength* is used to determine the location
> of values in the \**ParameterValuePtr* array, both on input and on output.
> For input/output and output parameters, it is used to determine whether to
> truncate character and binary C data on output:
>
> - For character C data, if the number of bytes available to return is
>   greater than or equal to *BufferLength*, the data in \**ParameterValuePtr*
>   is truncated to *BufferLength* less the length of a null-termination
>   character and is null-terminated by the driver.
> - For binary C data, if the number of bytes available to return is greater
>   than *BufferLength*, the data in \**ParameterValuePtr* is truncated to
>   *BufferLength* bytes.
>
> For all other types of C data, the *BufferLength* argument is ignored. The
> length of the \**ParameterValuePtr* buffer (if it is a single element) or the
> length of an element in the \**ParameterValuePtr* array (if the application
> calls **SQLSetStmtAttr** with an *Attribute* argument of
> SQL_ATTR_PARAMSET_SIZE to specify multiple values for each parameter) is
> assumed to be the length of the C data type.
>
> For streamed output or streamed input/output parameters, the *BufferLength*
> argument is ignored because the buffer length is specified in
> **SQLGetData**.

**Descriptors** (steps 3 and 6, and the failed-bind paragraph):

> Conceptually, **SQLBindParameter** performs the following steps in sequence:
>
> ...
> 3. Calls **SQLSetDescField** multiple times to assign values to the
>    following fields of the APD:
>    - Sets SQL_DESC_TYPE and SQL_DESC_CONCISE_TYPE to the value of
>      *ValueType*, except that if *ValueType* is one of the concise
>      identifiers of a datetime or interval subtype, it sets SQL_DESC_TYPE to
>      SQL_DATETIME or SQL_INTERVAL, respectively, sets SQL_DESC_CONCISE_TYPE
>      to the concise identifier, and sets SQL_DESC_DATETIME_INTERVAL_CODE to
>      the corresponding datetime or interval subcode.
>    - Sets the SQL_DESC_OCTET_LENGTH field to the value of *BufferLength*.
>    - Sets the SQL_DESC_DATA_PTR field to the value of *ParameterValue*.
>    - Sets the SQL_DESC_OCTET_LENGTH_PTR field to the value of
>      *StrLen_or_Ind*.
>    - Sets the SQL_DESC_INDICATOR_PTR field also to the value of
>      *StrLen_or_Ind*.
>
>    The *StrLen_or_Ind* parameter specifies both the indicator information and
>    the length for the parameter value.
> ...
> 6. Calls **SQLSetDescField** multiple times to assign values to the
>    following fields of the IPD:
>    - Sets SQL_DESC_TYPE and SQL_DESC_CONCISE_TYPE to the value of
>      *ParameterType*, except that if *ParameterType* is one of the concise
>      identifiers of a datetime or interval subtype, it sets SQL_DESC_TYPE to
>      SQL_DATETIME or SQL_INTERVAL, respectively, sets SQL_DESC_CONCISE_TYPE
>      to the concise identifier, and sets SQL_DESC_DATETIME_INTERVAL_CODE to
>      the corresponding datetime or interval subcode.
>    - Sets one or more of SQL_DESC_LENGTH, SQL_DESC_PRECISION, and
>      SQL_DESC_DATETIME_INTERVAL_PRECISION, as appropriate for
>      *ParameterType*.
>    - Sets SQL_DESC_SCALE to the value of *DecimalDigits*.
>
> If the call to **SQLBindParameter** fails, the content of the descriptor
> fields that it would have set in the APD are undefined, and the
> SQL_DESC_COUNT field of the APD is unchanged. In addition, the
> SQL_DESC_LENGTH, SQL_DESC_PRECISION, SQL_DESC_SCALE, and SQL_DESC_TYPE
> fields of the appropriate record in the IPD are undefined and the
> SQL_DESC_COUNT field of the IPD is unchanged.

### Resolved IPD `ColumnSize`/`DecimalDigits` reporting rules

These rules follow the digest above and close
`DEF-2026-12-19-ipd-does-not-report-column-size-and-decimal-digits`. The fix is
host-local descriptor reporting: no wire change, no SQL Server capture, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no baseline change, and no
`PENDING_REPLAY` entry. The reference decides every field; the capture is
silent on descriptor fields.

- **IPD `SQL_DESC_LENGTH` = `ColumnSize`** for the character SQL types
  `SQL_CHAR` (1), `SQL_VARCHAR` (12), `SQL_LONGVARCHAR` (-1), `SQL_WCHAR` (-8),
  `SQL_WVARCHAR` (-9), `SQL_WLONGVARCHAR` (-10); the binary SQL types
  `SQL_BINARY` (-2), `SQL_VARBINARY` (-3), `SQL_LONGVARBINARY` (-4); and the
  concise datetime/interval types `SQL_DATE`/`SQL_TIME`/`SQL_TIMESTAMP`
  (9/10/11), `SQL_TYPE_DATE`/`SQL_TYPE_TIME`/`SQL_TYPE_TIMESTAMP` (91/92/93),
  and `SQL_INTERVAL_YEAR` through `SQL_INTERVAL_MINUTE_TO_SECOND`
  (101..=113).
  - The reference bullet names only the narrow character SQL types; the wide
    `SQL_WCHAR`/`SQL_WVARCHAR`/`SQL_WLONGVARCHAR` are the same character family
    in Appendix D and the host's existing `column_size_is_mapped` already
    includes them. The wide types follow the same rule.
- **IPD `SQL_DESC_PRECISION` = `ColumnSize`** for `SQL_DECIMAL` (3),
  `SQL_NUMERIC` (2), `SQL_FLOAT` (6), `SQL_REAL` (7), and `SQL_DOUBLE` (8).
- **IPD `SQL_DESC_PRECISION` = `DecimalDigits`** for `SQL_TYPE_TIME` (92),
  `SQL_TYPE_TIMESTAMP` (93), the ODBC 2.x aliases `SQL_TIME` (10) and
  `SQL_TIMESTAMP` (11), and `SQL_INTERVAL_SECOND` (106),
  `SQL_INTERVAL_DAY_TO_SECOND` (110), `SQL_INTERVAL_HOUR_TO_SECOND` (112), and
  `SQL_INTERVAL_MINUTE_TO_SECOND` (113).
  - The reference bullet names only the 3.x `SQL_TYPE_TIME`/`SQL_TYPE_TIMESTAMP`;
    the 2.x concise `SQL_TIME`/`SQL_TIMESTAMP` are the same target types under
    "Table selection and ODBC 2.x aliasing" and follow the same rule.
    `SQL_DATE` (9) has no time-of-day precision and is not in this set.
  - The 2.x aliases are validated like the 3.x types:
    `decimal_digits_is_mapped` in `sdk/src/odbc/ffi/statement/exec.rs` includes
    `SQL_TIME` (10) and `SQL_TIMESTAMP` (11), so a negative `DecimalDigits`
    with either is `SQL_ERROR`/`HY104` (closing
    `DEF-2026-12-19-decimal-digits-validation-misses-2x-time-types`).
- **IPD `SQL_DESC_SCALE` = `DecimalDigits`** for `SQL_NUMERIC` (2) and
  `SQL_DECIMAL` (3).
- **All other `ParameterType`s ignore both arguments.** The IPD
  `SQL_DESC_LENGTH`, `SQL_DESC_PRECISION`, and `SQL_DESC_SCALE` report the
  host's unset default 0 (for example `SQL_INTEGER`, `SQL_SMALLINT`,
  `SQL_TINYINT`, `SQL_BIGINT`, `SQL_BIT`).
- **`SQL_DESC_DATETIME_INTERVAL_PRECISION` is not set.** The reference's
  `ParameterType` interval paragraph and Descriptors step 6 name it for the
  interval leading precision; in this host its identifier collides with
  `SQL_DESC_ROWS_PROCESSED_PTR` (conflict 18) and is deferred (phase-5 spec
  bullet (4)). The seconds precision (`SQL_DESC_PRECISION`) is set for the
  seconds-bearing interval types above.
- **APD fields are unchanged.** The reference assigns `SQL_DESC_TYPE`/
  `SQL_DESC_CONCISE_TYPE`/`SQL_DESC_DATETIME_INTERVAL_CODE`,
  `SQL_DESC_OCTET_LENGTH` (`BufferLength` for character/binary C data, the
  fixed C type size otherwise), `SQL_DESC_DATA_PTR`, `SQL_DESC_OCTET_LENGTH_PTR`,
  and `SQL_DESC_INDICATOR_PTR`; these are already implemented. `SQL_C_NUMERIC`
  and interval APD precision/scale are read, not set, by `SQLBindParameter`
  (the numeric-c-struct spec); no APD change is needed.
- **Consistency check (`HY021`) declared precision/scale for an IPD binding.**
  The effective `SQL_DESC_PRECISION` of an IPD binding is the mapped field
  above (`DecimalDigits` for time/timestamp/seconds-bearing interval,
  `ColumnSize` for the five numeric types, 0 otherwise), and the effective
  `SQL_DESC_SCALE` is `DecimalDigits` for `SQL_NUMERIC`/`SQL_DECIMAL`, 0
  otherwise. The phase-5 spec's consistency bullets (2) and (3) are updated
  accordingly; the APD binding keeps `ColumnSize` as the declared precision
  and `DecimalDigits` as the declared scale.
- **No capture.** The reference decides every field; the capture is silent on
  descriptor fields. The executable oracles are host-local: inline unit tests
  in `sdk/src/odbc/descriptor/mod.rs` and ABI assertions in
  `sdk/abi-tests/tests/statement_descriptor.rs` folded into
  `datetime_descriptor_fields_through_the_dll` (no new `#[test]`, so
  `STATEMENT_TEST_COUNT` stays 70).

## Frozen C-to-SQL input-conversion matrix

This section freezes the reference contract for the `SQLBindParameter`
input-conversion pairs. The "Resolved input-conversion rules" above keep their
character-to-exact-numeric and character-to-timestamp resolutions unchanged;
this section covers the date/time SQL targets, approximate-to-decimal, binary
values, GUID, and the interval families. It is a host-local spec: no capture,
baseline, or mock change belongs to it.

The governing contract is the input-conversion contract above: the tables "describe
how the driver or data source converts data sent to the data source; drivers are
required to support conversions from all ODBC C data types to the ODBC SQL data
types that they support." "Data is sent to the data source only if SQL_SUCCESS is
returned." (Converting Data from C to SQL Data Types.)

### Table selection and ODBC 2.x aliasing

- The governing table is selected by the C source type (`ValueType`): the numeric
  C types use C to SQL: Numeric, `SQL_C_BINARY` uses C to SQL: Binary,
  `SQL_C_TYPE_DATE` uses C to SQL: Date, `SQL_C_TYPE_TIME` uses C to SQL: Time,
  `SQL_C_TYPE_TIMESTAMP` uses C to SQL: Timestamp, `SQL_C_GUID` uses C to SQL:
  GUID, the year-month and day-time interval C types use their interval tables,
  and `SQL_C_CHAR`/`SQL_C_WCHAR` use C to SQL: Character (digested above).
- `SQL_C_DEFAULT` is not a conversion source of its own: at bind/execute the
  driver resolves it to the default C data type of the bound `ParameterType`
  (`SqlType::default_c_type`) before classification, then follows that C
  type's table and rows. The resolution is identical for `SQL_PARAM_INPUT`,
  `SQL_PARAM_INPUT_OUTPUT`, and output write-back, and for a `SQLSetPos`
  UPDATE bound column. The map is: `SQL_CHAR`/`SQL_VARCHAR`/`SQL_LONGVARCHAR`/
  `SQL_NUMERIC`/`SQL_DECIMAL` -> `SQL_C_CHAR`; `SQL_WCHAR`/`SQL_WVARCHAR`/
  `SQL_WLONGVARCHAR` -> `SQL_C_WCHAR`; `SQL_INTEGER` -> `SQL_C_SLONG`;
  `SQL_SMALLINT` -> `SQL_C_SSHORT`; `SQL_TINYINT` -> `SQL_C_STINYINT`;
  `SQL_BIGINT` -> `SQL_C_SBIGINT`; `SQL_REAL` -> `SQL_C_FLOAT`;
  `SQL_FLOAT`/`SQL_DOUBLE` -> `SQL_C_DOUBLE`; `SQL_BIT` -> `SQL_C_BIT`;
  `SQL_BINARY`/`SQL_VARBINARY`/`SQL_LONGVARBINARY` -> `SQL_C_BINARY`;
  `SQL_TYPE_DATE`/`SQL_DATE` -> `SQL_C_TYPE_DATE`; `SQL_TYPE_TIME`/`SQL_TIME`
  -> `SQL_C_TYPE_TIME`; `SQL_TYPE_TIMESTAMP`/`SQL_TIMESTAMP` ->
  `SQL_C_TYPE_TIMESTAMP`; `SQL_GUID` -> `SQL_C_GUID`; and each interval SQL
  type -> the matching `SQL_C_INTERVAL_*`. The resolved default C type follows
  its implemented state: `SQL_GUID` resolves to `SQL_C_GUID`, which converts
  (D12), and `SQL_INTERVAL_*` resolves to the matching `SQL_C_INTERVAL_*`,
  which converts (D13). An SQL type with no default C type is `HYC00` at the
  conversion layer (asserted by the unit test
  `sql_c_default_resolves_to_the_bound_sql_type_default_c_type` in
  `sdk/src/odbc/convert/parameter/mod.rs`); `SQLBindParameter` rejects an
  invalid `ParameterType` (for example 1234) with `HY004` at bind before any
  conversion.
- Within a table the rows are the mutually exclusive outcomes of one test; exactly
  one row applies.
- ODBC 2.x names share the same rows and behavior:
  - C types: `SQL_C_DATE` (9), `SQL_C_TIME` (10), and `SQL_C_TIMESTAMP` (11)
    are the ODBC 2.x C identifiers for the same data types that
    `SQL_C_TYPE_DATE` (91), `SQL_C_TYPE_TIME` (92), and `SQL_C_TYPE_TIMESTAMP`
    (93) name in ODBC 3.x. They are distinct values, not aliases: the driver
    maps 9/10/11 by argument position to the same conversion rows and behavior
    as 91/92/93.
  - SQL types: `SQL_DATE` (9), `SQL_TIME` (10), and `SQL_TIMESTAMP` (11) are the
    ODBC 2.x concise names for the data types that `SQL_TYPE_DATE` (91),
    `SQL_TYPE_TIME` (92), and `SQL_TYPE_TIMESTAMP` (93) name; they use the same
    target rows. The C-to-SQL tables spell the 3.x identifiers; a 2.x concise
    identifier is accepted as the same target type.
  - The numeric values overlap across the two arguments: `SQL_C_DATE = 9 =
    SQL_DATE`, `SQL_C_TIME = 10 = SQL_TIME`, and `SQL_C_TIMESTAMP = 11 =
    SQL_TIMESTAMP`. The driver interprets 9/10/11 by argument position: as
    `ValueType` they are the 2.x C types, and as `ParameterType` they are the
    2.x concise SQL types.
  - The C to SQL: Numeric table also names the 2.x numeric C identifiers
    `SQL_C_LONG` (4), `SQL_C_SHORT` (5), and `SQL_C_TINYINT` (-6). This host's
    known-C-type set is the 3.x family (`SQL_C_SLONG` -16, `SQL_C_SSHORT` -15,
    `SQL_C_STINYINT` -26), so the exact-numeric conversion cases use those; the
    2.x numeric aliases are a separate known-C-type gap.
- Where the generic "Rules for Conversions" page conflicts with a
  function-specific C-to-SQL table, the function-specific table governs. The
  already-resolved exact-numeric `22001` case is one instance (the C to SQL Data
  Conversion Examples' `22003` is the conflicting source and is not followed);
  the same precedence applies to the new rows.

### Accepted literal grammar and value validity

- Character sources reuse the numeric-literal grammar and the date/time/timestamp
  escape grammar above. `date-value` is `yyyy-mm-dd`, `time-value` is
  `hh:mm:ss[.f...]`, and `timestamp-value` is `date-value`, one blank, and
  `time-value`. Leading and trailing blanks are ignored for
  character-to-numeric/date/time/timestamp.
- Date fields must conform to the Gregorian calendar; time fields have valid
  hours 00-23, minutes 00-59, and seconds 00-61 (SQL Data Types). The
  year/month/day/hour/minute/second fields of the datetime C structures must
  conform to the Gregorian calendar (C Data Types).
- `TIMESTAMP_STRUCT.fraction` is nanoseconds, 0 through 999,999,999. The
  binding's `DecimalDigits` is the timestamp precision (`SQL_DESC_PRECISION`);
  fractional seconds beyond it are truncated.
- A temporal C structure with an out-of-range calendar field or fraction is an
  invalid structure.

### SQLSTATE precedence, keyed by the governing C source type

The family check comes first: an undefined pair is `07006`, a defined but
deferred pair is `HYC00`, and only then are value-validity and length states
applied.

- **Undefined pair -> `07006`.** When the target SQL type is not in the governing
  C source type's table, the pair is undefined: `07006`. Examples:
  `SQL_C_TYPE_DATE -> SQL_TYPE_TIME`, `SQL_C_TYPE_TIME -> SQL_TYPE_DATE`,
  `SQL_C_TYPE_DATE -> SQL_INTEGER`, `SQL_C_GUID -> SQL_INTEGER`,
  `SQL_C_NUMERIC -> SQL_TYPE_DATE`, `SQL_C_BINARY -> SQL_GUID`,
  `SQL_C_FLOAT`/`SQL_C_DOUBLE -> SQL_INTERVAL_*` (footnote [a] limits interval
  targets to exact numeric C types), `SQL_C_LONG -> SQL_INTERVAL_DAY_TO_SECOND`
  (an exact numeric source has only the six single-field interval targets), and
  `SQL_C_INTERVAL_DAY_TO_SECOND -> SQL_REAL`/`SQL_INTEGER` (an interval C
  source has character, interval, and single-field exact numeric targets). A
  pair that is defined is never `07006`.
- **Deferred pair -> `HYC00`.** `HYC00` is used only for a defined pair this
  slice defers: exact numeric sources to the single-field interval SQL targets
  (D3, policy-declined). `SQL_C_DEFAULT` is resolved to the bound SQL type's
  default C type before this check, so it is never deferred on its own; the
  resolved C type's state decides. `SQL_C_NUMERIC` input (D11),
  `SQL_C_GUID` input (D12), and character-to-binary (D9) convert to their
  defined targets. The interval C source types convert to their defined targets
  (D13): the six character targets, the single-field exact numeric target for a
  single-field interval, and the interval target for the same interval class; a
  cross-class interval target is `07006`. `HYC00` must not stand in for
  `07006`; a deferred pair still answers `07006` for a target outside its
  table. Data-at-execution is an input mode, not a deferred
  pair: the assembled value enters the same family check at the final
  `SQLParamData` and a rejected pair sends no frame. `SQLPutData` ignores the
  length for a fixed C type and reads its size (`sizeof(SQL_NUMERIC_STRUCT)` is
  19 bytes), so the pair check produces the SQLSTATE, not the chunk decode.
- **Character source (`SQL_C_CHAR`/`SQL_C_WCHAR`)** (C to SQL: Character, already
  digested):
  - invalid date/time/timestamp text, including an invalid calendar field ->
    `22018` (the character table has no separate calendar state);
  - a valid *ODBC-time-literal* (`hh:mm:ss[.f...]`) is n/a for a
    `SQL_TYPE_TIME` or `SQL_TYPE_TIMESTAMP` target whatever its fractional
    seconds: the fraction is part of the literal, and neither table defines a
    time-literal truncation state (the time row lists a valid time literal as
    n/a; the timestamp row lists a valid time literal as n/a, with the date set
    to the current date). Only a timestamp-literal is the truncation row;
  - an *ODBC-timestamp-literal* whose fractional seconds are truncated when
    converted to `SQL_TYPE_TIME` (fractional seconds portion nonzero) or to
    `SQL_TYPE_TIMESTAMP` (fractional seconds beyond the bound precision) ->
    `22008`;
  - data longer than `ColumnSize` -> `22001`. The C to SQL: Character
    date/time/timestamp rows define only validity states (n/a / `22008` /
    `22018`), so the reference is silent on over-length character data to a
    datetime target; this `22001` is a driver-defined application of the host's
    general right-truncation rule and is marked NOT reference-derived in the
    planned scenario.
- **Temporal source (`SQL_C_TYPE_DATE`/`TIME`/`TIMESTAMP`)** (C to SQL:
  Date/Time/Timestamp):
  - an invalid structure -> `22007` when the target preserves the value
    (`date -> date`, `date -> timestamp`, `time -> time`,
    `time -> timestamp`, `timestamp -> timestamp`);
  - `timestamp -> date` with nonzero time fields -> `22008`; `timestamp -> time`
    with nonzero fractional seconds -> `22008`; `timestamp -> timestamp` with
    fractional seconds truncated -> `22008`; a timestamp whose date/time part is
    invalid for the target -> `22007`;
  - temporal -> character with an invalid structure -> `22008` (the
    date/time/timestamp-to-character row's "Data value is not a valid ..."
    state); character output longer than the column length -> `22001`.
- **Numeric source -> exact numeric** (C to SQL: Numeric): data converted
  without truncation or with fractional truncation -> `n/a` (a driver may
  optionally return `SQL_SUCCESS_WITH_INFO`/`01S07`); truncation of whole digits
  -> `22003`; a value outside the target's range -> `22003`. Numeric -> BIT
  follows its row (0 or 1 -> `n/a`; between 0 and 2 but not 1 -> `22001`; below 0
  or at least 2 -> `22003`). An interval target is defined only for the six
  single-field interval SQL types and only for an exact numeric C source
  (footnote [a]); an approximate source or a multi-field interval target is
  `07006`.
- **Character source -> exact numeric**: the already-resolved rule governs
  (fractional or whole-digit loss -> `22001`, non-literal -> `22018`,
  out-of-domain -> `22003`).
- **Binary source (`SQL_C_BINARY`)** (C to SQL: Binary):
  - to a character or binary target, data longer than the column length ->
    `22001` (byte length for the ANSI character and binary targets, character
    length for the wide character targets);
  - to a numeric/date/time/timestamp target, a byte length that does not equal
    the target's SQL data length -> `22003`. The reference does not define
    "SQL data length"; this host defines it as the corresponding C structure
    size (6 bytes for date and time, 16 for timestamp, and the fixed numeric
    width otherwise). That choice is driver-defined, not a reference rule.
- **Interval source (`SQL_C_INTERVAL_*`)** (C to SQL: Year-Month and Day-Time
  Intervals): character, single-field exact numeric, and interval targets only.
  An approximate target is `07006`, and a multi-field C interval has no exact
  numeric target (`07006`). Every defined interval-source pair converts (D13):
  to a character target as the interval literal text, to the single-field
  exact numeric target of a single-field interval, and to an interval target
  of the same interval class; a cross-class interval target is `07006`. A
  whole-field overflow or fractional-second truncation is `22015`/`01S07` per
  the interval tables.

### Implemented versus deferred pairs mapped to the current host state

The shipped input-conversion slice (`sdk/src/odbc/convert/parameter.rs`) runs
the family check first: an undefined pair is `07006`, and `HYC00` applies only
to a defined pair the slice defers.

Implemented pairs:

- `SQL_C_DEFAULT` to every SQL type with a default C type: resolved first to
  that default C type and converted by its row (D8);
- character sources (`SQL_C_CHAR`/`SQL_C_WCHAR`) to the character, exact
  numeric, approximate numeric, bit, date, time, timestamp, and interval SQL
  targets (the exact-numeric and timestamp rows resolve as in "Resolved
  input-conversion rules"; character-to-interval SQL D10 produces the target
  literal text and its `22015`/`22018` states);
- approximate (`SQL_C_FLOAT`/`SQL_C_DOUBLE`) to exact numeric;
- binary (`SQL_C_BINARY`) to the binary, character, fixed numeric, bit, date,
  time, and timestamp targets;
- temporal structures (`SQL_C_TYPE_DATE`/`SQL_C_TYPE_TIME`/
  `SQL_C_TYPE_TIMESTAMP`, and the ODBC 2.x C identifiers `SQL_C_DATE`/
  `SQL_C_TIME`/`SQL_C_TIMESTAMP`, which map by argument position) to the
  date/time/timestamp and character targets;
- `SQL_C_NUMERIC` input parameters to their defined C-to-SQL targets (D11);
- `SQL_C_GUID` input to the six character targets and `SQL_GUID` (D12);
- character sources to the binary SQL target as hex bytes (D9);
- interval C structures (`SQL_C_INTERVAL_*`) to the character targets, the
  single-field exact numeric target for a single-field interval, and the
  same-class interval target (D13).

The ODBC 2.x temporal C identifiers are already accepted by the production
path: the `3-sql-bind-parameter-input-conversion` dependency landed
`is_known_c_type` (9/10/11), `c_type_size` (6/6/16), and the `source_family`
mapping in `sdk/src/odbc/convert/`, and the FFI gate uses `is_known_c_type`, so
`SQLBindParameter` accepts them today. This fixture freezes that acceptance;
the coder adds only the regression tests named under "Frozen-matrix conformance
cases" and no behavior change is expected.

Deferred to `HYC00` (defined pairs this slice does not implement):

- exact numeric sources to the single-field interval SQL targets (D3,
  policy-declined).

A `SQL_C_DEFAULT` pair is not listed: it resolves to the bound SQL type's
default C type and inherits that C type's state before the check.

Every undefined pair is `07006`, never `HYC00`: a GUID target outside the six
character types and `SQL_GUID` (`SQL_C_GUID -> SQL_INTEGER`),
`SQL_C_NUMERIC -> SQL_TYPE_DATE`, an exact numeric source to a multi-field
interval SQL target (`SQL_C_LONG -> SQL_INTERVAL_DAY_TO_SECOND`), and an
interval C source to an approximate target or, when the C interval is
multi-field, to an exact numeric target (`SQL_C_INTERVAL_DAY_TO_SECOND ->
SQL_REAL`/`SQL_INTEGER`).

Data-at-execution is an input mode, not a deferred pair: the assembled value
enters the same family check at the final `SQLParamData`, so a DAE
`SQL_C_NUMERIC` bound to `SQL_TYPE_DATE` is `07006` with no frame.

### Frozen-matrix conformance cases

Until 2026-12-15 the capture tool never
executed a parameterized statement; the bound-value execute capture now pins
the character, numeric, approximate, NULL, and date-to-timestamp success paths
against SQL Server (see "Captured SQL Server scenarios"). The remaining frozen
matrix below is asserted in the direct SDK conformance test
`test-harness/tests/statement_parameter_conversions.rs`, grouped by C-source
family and state; every row is `host-local (SDK)` and mock-verified (a
successful conversion reaches the mock, and a rejected one leaves the mock
report file unchanged), except the descriptor rows, which read the APD/ARD/IPD
host-locally without a frame (`host-local (SDK)` in
`test-harness/tests/statement_descriptor.rs` and `host-local (SDK unit)` in
`sdk/src/odbc/ffi/statement/mod.rs`).

The rows are covered by these grouped tests:

- `bind_parameter_character_text_converts_to_date_and_time_targets`,
  `bind_parameter_character_date_and_time_text_with_invalid_values_is_22018`,
  `bind_parameter_character_time_literal_with_fraction_is_accepted`,
  `bind_parameter_character_timestamp_text_to_date_with_nonzero_time_is_22008`,
  and `bind_parameter_character_date_text_longer_than_the_column_is_22001`
  (character sources);
- `bind_parameter_temporal_structures_convert_to_temporal_and_character_targets`,
  `bind_parameter_odbc2_temporal_c_identifiers_share_the_temporal_rows`,
  `bind_parameter_accepts_odbc2_temporal_c_types`,
  `bind_parameter_apd_reports_odbc2_temporal_c_type_fields`,
  `bind_parameter_apd_reports_datetime_descriptor_fields`,
  `bind_col_ard_reports_datetime_descriptor_fields`,
  `bind_parameter_ipd_reports_datetime_descriptor_fields`,
  `bind_parameter_temporal_structures_with_invalid_values_are_22007`,
  `bind_parameter_temporal_structures_reject_datetime_overflow`,
  `bind_parameter_temporal_structures_to_character_reject_invalid_and_short_targets`,
  and `bind_parameter_temporal_structures_reject_undefined_targets`
  (temporal sources and descriptor reporting);
- `bind_parameter_approximate_values_convert_to_exact_numeric`,
  `bind_parameter_approximate_values_reject_whole_digit_loss_and_range`, and
  `bind_parameter_approximate_to_interval_is_undefined` (approximate numeric);
- `bind_parameter_exact_numeric_to_multi_field_interval_is_undefined` (exact
  numeric to a multi-field interval);
- `bind_parameter_interval_sources_reject_approximate_and_multi_field_exact_targets`
  (interval sources);
- `bind_parameter_binary_values_convert_to_binary_and_character_targets`,
  `bind_parameter_binary_values_convert_to_fixed_targets`,
  `bind_parameter_binary_values_reject_overflow_and_length_mismatch`, and
  `bind_parameter_binary_to_guid_is_undefined` (binary);
- `bind_parameter_default_c_type_resolves_before_classification`,
  `bind_parameter_default_c_type_covers_every_default_target`, and
  `sql_c_default_resolves_to_the_bound_sql_type_default_c_type` (`SQL_C_DEFAULT`
  resolution, D8; the third is the unit test in
  `sdk/src/odbc/convert/parameter/mod.rs`, which also pins the conversion-layer
  `HYC00` fallback for an SQL type with no default C type, while an invalid
  `ParameterType` is `HY004` at bind);
- `bind_parameter_character_interval_literal_converts_to_the_target_literal`,
  `bind_parameter_character_interval_overflow_is_22015`,
  `bind_parameter_character_interval_invalid_is_22018`, and
  `bind_parameter_interval_sources_convert_to_character_exact_and_same_class`
  (character-to-interval SQL D10 and interval C source D13);
- `bind_parameter_numeric_struct_single_field_interval_is_hyc00`,
  `bind_parameter_odbc2_numeric_c_ids_single_field_interval_deferred`,
  `bind_parameter_deferred_sources_still_reject_undefined_targets`,
  `bind_parameter_data_at_execution_is_input_in_parts`, and
  `bind_parameter_data_at_execution_pair_check_precedes_the_deferred_c_type`
  (D3 deferral, undefined precedence, and data-at-execution);
- `output_parameter_write_back_converts_binary_numeric_and_default`
  and `output_parameter_conversion_failure_reports_the_conversion_sqlstate`
  (narrowed output write-back gate: `to_c::convert` decides; the first covers
  `SQL_C_BINARY`, `SQL_C_NUMERIC`, and `SQL_C_DEFAULT` output write-back, while
  GUID and interval output write-back are covered host-locally by the unit test
  `output_write_back_gate_defers_to_the_sql_to_c_matrix` in
  `sdk/src/odbc/convert/parameter/mod.rs`, because the mock has no GUID or
  interval output record).

The six ODBC 2.x success rows are asserted by
`bind_parameter_odbc2_temporal_c_identifiers_share_the_temporal_rows` in
`test-harness/tests/statement_parameter_conversions.rs`; the coder extends that
test with the undefined `SQL_C_DATE -> SQL_TYPE_TIME` `07006` pair.
`bind_parameter_accepts_odbc2_temporal_c_types` and
`bind_parameter_apd_reports_odbc2_temporal_c_type_fields` are host unit tests
in `sdk/src/odbc/ffi/statement/mod.rs`; the first binds 9/10/11 successfully
and keeps `HY003` for an identifier outside the known set, and the second reads
the APD's `SQL_DESC_TYPE` (`SQL_DATETIME` 9), `SQL_DESC_CONCISE_TYPE`
(9/10/11), `SQL_DESC_DATETIME_INTERVAL_CODE` (1/2/3), and
`SQL_DESC_OCTET_LENGTH` (6/6/16) through `SQLGetDescField`. The reference's
`SQL_DESC_TYPE`/`SQL_DESC_DATETIME_INTERVAL_CODE` rule is resolved under
"Resolved descriptor-reporting rules" and asserted for both identifier families
by the three new direct SDK tests in
`test-harness/tests/statement_descriptor.rs`:
`bind_parameter_apd_reports_datetime_descriptor_fields`,
`bind_col_ard_reports_datetime_descriptor_fields`, and
`bind_parameter_ipd_reports_datetime_descriptor_fields`. 9/10/11 are inside
`is_known_c_type`, so the `HY003` gate for an identifier outside the known set
is unchanged; as `ParameterType` the same three values remain the
already-accepted ODBC 2.x concise SQL types
(`SQL_DATE`/`SQL_TIME`/`SQL_TIMESTAMP`).

Binary-to-binary success (`SQL_C_BINARY -> SQL_BINARY`/`SQL_VARBINARY`/
`SQL_LONGVARBINARY`) is covered by a host unit test in
`sdk/src/odbc/convert/parameter.rs` (asserting the same byte value), because the
mock and samples do not model a binary parameter literal and answer `HYC00` for
a binary parameter; no mock or sample change is made. The direct SDK test covers
the `SQL_C_BINARY -> SQL_CHAR`/`SQL_VARCHAR` round trip (the host yields a text
cell the mock substitutes) and the binary-to-fixed-target round trip.

| Planned scenario | C type | SQL target | ColumnSize / DecimalDigits | Value | Expected return / SQLSTATE | Capture / portability |
| --- | --- | --- | --- | --- | --- | --- |
| `bind_parameter_input_character_date` | `SQL_C_CHAR` | `SQL_TYPE_DATE` | 10 / 0 | `"2024-02-29"` | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_character_time` | `SQL_C_CHAR` | `SQL_TYPE_TIME` | 8 / 0 | `"10:30:00"` | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_character_date_concise` | `SQL_C_CHAR` | `SQL_DATE` | 10 / 0 | `"2024-02-29"` | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_character_time_concise` | `SQL_C_CHAR` | `SQL_TIME` | 8 / 0 | `"10:30:00"` | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_wide_character_date` | `SQL_C_WCHAR` | `SQL_TYPE_DATE` | 10 / 0 | `"2024-02-29"` | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_character_date_from_timestamp_nonzero_time` | `SQL_C_CHAR` | `SQL_TYPE_DATE` | 10 / 0 | `"2024-02-29 10:30:00"` | `SQL_ERROR` / `22008` | host-local (SDK) |
| `bind_parameter_input_character_timestamp_fraction_to_time` | `SQL_C_CHAR` | `SQL_TYPE_TIME` | 8 / 0 | `"2024-02-29 10:30:00.1"` | `SQL_ERROR` / `22008` | host-local (SDK) |
| `bind_parameter_input_character_date_invalid_text` | `SQL_C_CHAR` | `SQL_TYPE_DATE` | 10 / 0 | `"not-a-date"` | `SQL_ERROR` / `22018` | host-local (SDK) |
| `bind_parameter_input_character_date_invalid_calendar` | `SQL_C_CHAR` | `SQL_TYPE_DATE` | 10 / 0 | `"2024-02-30"` | `SQL_ERROR` / `22018` | host-local (SDK) |
| `bind_parameter_input_character_date_too_long` | `SQL_C_CHAR` | `SQL_TYPE_DATE` | 5 / 0 | `"2024-02-29"` | `SQL_ERROR` / `22001` (driver-defined, NOT reference-derived) | host-local (SDK) |
| `bind_parameter_input_character_binary` | `SQL_C_CHAR` | `SQL_BINARY` | 4 / 0 | `"01FF"` | `SQL_SUCCESS`; converted to the hex bytes (D9) | host-local (SDK) |
| `bind_parameter_input_date_structure_to_date` | `SQL_C_TYPE_DATE` | `SQL_TYPE_DATE` | 10 / 0 | 2024-02-29 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_date_structure_to_timestamp` | `SQL_C_TYPE_DATE` | `SQL_TYPE_TIMESTAMP` | 23 / 0 | 2024-02-29 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_time_structure_to_time` | `SQL_C_TYPE_TIME` | `SQL_TYPE_TIME` | 8 / 0 | 10:30:00 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_time_structure_to_timestamp` | `SQL_C_TYPE_TIME` | `SQL_TYPE_TIMESTAMP` | 23 / 0 | 10:30:00 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_timestamp_structure_to_timestamp` | `SQL_C_TYPE_TIMESTAMP` | `SQL_TYPE_TIMESTAMP` | 23 / 0 | 2024-02-29 10:30:00 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_timestamp_structure_to_date` | `SQL_C_TYPE_TIMESTAMP` | `SQL_TYPE_DATE` | 10 / 0 | 2024-02-29 00:00:00 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_timestamp_structure_to_time` | `SQL_C_TYPE_TIMESTAMP` | `SQL_TYPE_TIME` | 8 / 0 | 2024-02-29 10:30:00.000000000 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_date_structure_to_character` | `SQL_C_TYPE_DATE` | `SQL_CHAR` | 10 / 0 | 2024-02-29 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_time_structure_to_character` | `SQL_C_TYPE_TIME` | `SQL_CHAR` | 8 / 0 | 10:30:00 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_timestamp_structure_to_character` | `SQL_C_TYPE_TIMESTAMP` | `SQL_CHAR` | 19 / 0 | 2024-02-29 10:30:00 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_odbc2_date_structure_to_date` | `SQL_C_DATE` (9) | `SQL_TYPE_DATE` | 10 / 0 | 2024-02-29 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_odbc2_time_structure_to_time` | `SQL_C_TIME` (10) | `SQL_TYPE_TIME` | 8 / 0 | 10:30:00 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_odbc2_timestamp_structure_to_timestamp` | `SQL_C_TIMESTAMP` (11) | `SQL_TYPE_TIMESTAMP` | 23 / 0 | 2024-02-29 10:30:00 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_odbc2_date_structure_to_character` | `SQL_C_DATE` (9) | `SQL_CHAR` | 10 / 0 | 2024-02-29 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_odbc2_time_structure_to_character` | `SQL_C_TIME` (10) | `SQL_CHAR` | 8 / 0 | 10:30:00 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_odbc2_timestamp_structure_to_character` | `SQL_C_TIMESTAMP` (11) | `SQL_CHAR` | 19 / 0 | 2024-02-29 10:30:00 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_date_structure_invalid` | `SQL_C_TYPE_DATE` | `SQL_TYPE_DATE` | 10 / 0 | month 13 | `SQL_ERROR` / `22007` | host-local (SDK) |
| `bind_parameter_input_time_structure_invalid` | `SQL_C_TYPE_TIME` | `SQL_TYPE_TIME` | 8 / 0 | hour 24 | `SQL_ERROR` / `22007` | host-local (SDK) |
| `bind_parameter_input_timestamp_structure_invalid` | `SQL_C_TYPE_TIMESTAMP` | `SQL_TYPE_TIMESTAMP` | 23 / 0 | day 30 in February | `SQL_ERROR` / `22007` | host-local (SDK) |
| `bind_parameter_input_timestamp_structure_to_date_nonzero_time` | `SQL_C_TYPE_TIMESTAMP` | `SQL_TYPE_DATE` | 10 / 0 | 2024-02-29 10:30:00 | `SQL_ERROR` / `22008` | host-local (SDK) |
| `bind_parameter_input_timestamp_structure_to_time_nonzero_fraction` | `SQL_C_TYPE_TIMESTAMP` | `SQL_TYPE_TIME` | 8 / 0 | 10:30:00.500000000 | `SQL_ERROR` / `22008` | host-local (SDK) |
| `bind_parameter_input_timestamp_structure_fraction_truncated` | `SQL_C_TYPE_TIMESTAMP` | `SQL_TYPE_TIMESTAMP` | 23 / 3 | 10:30:00.123456000 | `SQL_ERROR` / `22008` | host-local (SDK) |
| `bind_parameter_input_date_structure_invalid_to_character` | `SQL_C_TYPE_DATE` | `SQL_CHAR` | 10 / 0 | month 13 | `SQL_ERROR` / `22008` | host-local (SDK) |
| `bind_parameter_input_time_structure_invalid_to_character` | `SQL_C_TYPE_TIME` | `SQL_CHAR` | 8 / 0 | hour 24 | `SQL_ERROR` / `22008` | host-local (SDK) |
| `bind_parameter_input_timestamp_structure_invalid_to_character` | `SQL_C_TYPE_TIMESTAMP` | `SQL_CHAR` | 19 / 0 | day 30 in February | `SQL_ERROR` / `22008` | host-local (SDK) |
| `bind_parameter_input_date_structure_to_time_undefined` | `SQL_C_TYPE_DATE` | `SQL_TYPE_TIME` | 8 / 0 | 2024-02-29 | `SQL_ERROR` / `07006` | host-local (SDK) |
| `bind_parameter_input_time_structure_to_date_undefined` | `SQL_C_TYPE_TIME` | `SQL_TYPE_DATE` | 10 / 0 | 10:30:00 | `SQL_ERROR` / `07006` | host-local (SDK) |
| `bind_parameter_input_date_structure_to_integer_undefined` | `SQL_C_TYPE_DATE` | `SQL_INTEGER` | 10 / 0 | 2024-02-29 | `SQL_ERROR` / `07006` | host-local (SDK) |
| `bind_parameter_input_odbc2_date_structure_to_time_undefined` | `SQL_C_DATE` (9) | `SQL_TYPE_TIME` | 8 / 0 | 2024-02-29 | `SQL_ERROR` / `07006` | host-local (SDK) |
| `bind_parameter_apd_odbc2_temporal_c_type_fields` | `SQL_C_DATE` (9) / `SQL_C_TIME` (10) / `SQL_C_TIMESTAMP` (11) | APD record 1 (no SQL target) | — | — | `SQL_SUCCESS`; APD `SQL_DESC_TYPE` = `SQL_DATETIME` (9), `SQL_DESC_CONCISE_TYPE` = 9/10/11, `SQL_DESC_DATETIME_INTERVAL_CODE` = 1/2/3, and `SQL_DESC_OCTET_LENGTH` = 6/6/16 | host-local (SDK unit) |
| `bind_parameter_apd_reports_datetime_descriptor_fields` | `SQL_C_TYPE_DATE`/`TIME`/`TIMESTAMP` (91/92/93) and `SQL_C_DATE`/`TIME`/`TIMESTAMP` (9/10/11) | APD record 1 (no SQL target) | — | — | `SQL_SUCCESS`; APD `SQL_DESC_TYPE` = 9, `SQL_DESC_CONCISE_TYPE` = 91/92/93 or 9/10/11, `SQL_DESC_DATETIME_INTERVAL_CODE` = 1/2/3, `SQL_DESC_OCTET_LENGTH` = 6/6/16; `SQLGetDescRec`/`W` `TypePtr` = 9, `SubTypePtr` = 1/2/3, `LengthPtr` = 6/6/16 | host-local (SDK) |
| `bind_col_ard_reports_datetime_descriptor_fields` | `SQL_C_TYPE_DATE`/`TIME`/`TIMESTAMP` (91/92/93) and `SQL_C_DATE`/`TIME`/`TIMESTAMP` (9/10/11) | ARD record 1 (no SQL target) | — | — | `SQL_SUCCESS`; ARD `SQL_DESC_TYPE` = 9, `SQL_DESC_CONCISE_TYPE` = 91/92/93 or 9/10/11, `SQL_DESC_DATETIME_INTERVAL_CODE` = 1/2/3, `SQL_DESC_OCTET_LENGTH` = 6/6/16; `SQLGetDescRec`/`W` `TypePtr` = 9, `SubTypePtr` = 1/2/3, `LengthPtr` = 6/6/16 | host-local (SDK) |
| `bind_parameter_ipd_reports_datetime_descriptor_fields` | `SQL_C_TYPE_*`/`SQL_C_*` with `SQL_TYPE_*`/`SQL_*` (91/92/93 or 9/10/11) | IPD record 1 | — | — | `SQL_SUCCESS`; IPD `SQL_DESC_TYPE` = 9, `SQL_DESC_CONCISE_TYPE` = 91/92/93 or 9/10/11, `SQL_DESC_DATETIME_INTERVAL_CODE` = 1/2/3; `SQLGetDescRec`/`W` `TypePtr` = 9, `SubTypePtr` = 1/2/3 | host-local (SDK) |
| `bind_parameter_input_double_decimal` | `SQL_C_DOUBLE` | `SQL_DECIMAL` | 6 / 2 | 1234.56 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_float_numeric` | `SQL_C_FLOAT` | `SQL_NUMERIC` | 6 / 2 | -1234.56 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_double_decimal_fraction_truncated` | `SQL_C_DOUBLE` | `SQL_DECIMAL` | 6 / 1 | 1234.56 | `SQL_SUCCESS_WITH_INFO` / `01S07` (or `SQL_SUCCESS`) | host-local (SDK) |
| `bind_parameter_input_double_decimal_whole_digit_truncated` | `SQL_C_DOUBLE` | `SQL_DECIMAL` | 4 / 0 | 12345.0 | `SQL_ERROR` / `22003` | host-local (SDK) |
| `bind_parameter_input_double_decimal_out_of_range` | `SQL_C_DOUBLE` | `SQL_DECIMAL` | 38 / 0 | `1e40` | `SQL_ERROR` / `22003` | host-local (SDK) |
| `bind_parameter_input_double_interval_undefined` | `SQL_C_DOUBLE` | `SQL_INTERVAL_DAY` | 10 / 0 | 1234.56 | `SQL_ERROR` / `07006` | host-local (SDK) |
| `bind_parameter_input_long_multifield_interval_undefined` | `SQL_C_LONG` (`SQL_C_SLONG`) | `SQL_INTERVAL_DAY_TO_SECOND` | 10 / 0 | 42 | `SQL_ERROR` / `07006` | host-local (SDK) |
| `bind_parameter_input_interval_approximate_undefined` | `SQL_C_INTERVAL_DAY_TO_SECOND` | `SQL_REAL` | 10 / 0 | a DAY_TO_SECOND interval | `SQL_ERROR` / `07006` | host-local (SDK) |
| `bind_parameter_input_interval_multifield_exact_undefined` | `SQL_C_INTERVAL_DAY_TO_SECOND` | `SQL_INTEGER` | 10 / 0 | a DAY_TO_SECOND interval | `SQL_ERROR` / `07006` | host-local (SDK) |
| `bind_parameter_input_binary_binary` | `SQL_C_BINARY` | `SQL_BINARY` | 4 / 0 | 0x01020304 | `SQL_SUCCESS` | host-local (SDK unit) |
| `bind_parameter_input_binary_varbinary` | `SQL_C_BINARY` | `SQL_VARBINARY` | 4 / 0 | 0x01020304 | `SQL_SUCCESS` | host-local (SDK unit) |
| `bind_parameter_input_binary_character` | `SQL_C_BINARY` | `SQL_CHAR` | 4 / 0 | 0x01020304 | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_binary_integer` | `SQL_C_BINARY` | `SQL_INTEGER` | 4 / 0 | 4 bytes | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_binary_date` | `SQL_C_BINARY` | `SQL_TYPE_DATE` | 10 / 0 | 6 bytes | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_binary_timestamp` | `SQL_C_BINARY` | `SQL_TYPE_TIMESTAMP` | 23 / 0 | 16 bytes | `SQL_SUCCESS` | host-local (SDK) |
| `bind_parameter_input_binary_varbinary_too_long` | `SQL_C_BINARY` | `SQL_VARBINARY` | 2 / 0 | 4 bytes | `SQL_ERROR` / `22001` | host-local (SDK) |
| `bind_parameter_input_binary_character_too_long` | `SQL_C_BINARY` | `SQL_CHAR` | 2 / 0 | 4 bytes | `SQL_ERROR` / `22001` | host-local (SDK) |
| `bind_parameter_input_binary_integer_length_mismatch` | `SQL_C_BINARY` | `SQL_INTEGER` | 4 / 0 | 3 bytes | `SQL_ERROR` / `22003` | host-local (SDK) |
| `bind_parameter_input_binary_date_length_mismatch` | `SQL_C_BINARY` | `SQL_TYPE_DATE` | 10 / 0 | 4 bytes | `SQL_ERROR` / `22003` | host-local (SDK) |
| `bind_parameter_input_binary_guid_undefined` | `SQL_C_BINARY` | `SQL_GUID` | 16 / 0 | 16 bytes | `SQL_ERROR` / `07006` | host-local (SDK) |
| `bind_parameter_input_default_varchar` | `SQL_C_DEFAULT` | `SQL_VARCHAR` | 20 / 0 | `"3"` | `SQL_SUCCESS` (resolves to `SQL_C_CHAR`; sent as text) | host-local (SDK) |
| `bind_parameter_input_default_wvarchar` | `SQL_C_DEFAULT` | `SQL_WVARCHAR` | 20 / 0 | `"3"` (UTF-16LE) | `SQL_SUCCESS` (resolves to `SQL_C_WCHAR`) | host-local (SDK) |
| `bind_parameter_input_default_integer_family` | `SQL_C_DEFAULT` | `SQL_INTEGER` / `SQL_SMALLINT` / `SQL_TINYINT` / `SQL_BIGINT` | 10 / 0 | 3 / 3 / 3 / 3 | `SQL_SUCCESS` (resolves to `SQL_C_SLONG` / `SQL_C_SSHORT` / `SQL_C_STINYINT` / `SQL_C_SBIGINT`) | host-local (SDK) |
| `bind_parameter_input_default_decimal_numeric` | `SQL_C_DEFAULT` | `SQL_DECIMAL` / `SQL_NUMERIC` | 6 / 2 | `"12.34"` | `SQL_SUCCESS` (resolves to `SQL_C_CHAR`; exact numeric text) | host-local (SDK) |
| `bind_parameter_input_default_approximate_and_bit` | `SQL_C_DEFAULT` | `SQL_DOUBLE` / `SQL_FLOAT` / `SQL_REAL` / `SQL_BIT` | 10 / 0 | 3.0 / 3.0 / 3.0 / true | `SQL_SUCCESS` (resolves to `SQL_C_DOUBLE` / `SQL_C_DOUBLE` / `SQL_C_FLOAT` / `SQL_C_BIT`) | host-local (SDK) |
| `bind_parameter_input_default_binary` | `SQL_C_DEFAULT` | `SQL_BINARY` / `SQL_VARBINARY` | 4 / 0 | 0x01020304 | `SQL_SUCCESS` (resolves to `SQL_C_BINARY`) | host-local (SDK) |
| `bind_parameter_input_default_datetime` | `SQL_C_DEFAULT` | `SQL_TYPE_DATE` / `SQL_TYPE_TIME` / `SQL_TYPE_TIMESTAMP` | 10 / 0, 8 / 0, 23 / 0 | 2024-02-29, 10:30:00, 2024-02-29 10:30:00 | `SQL_SUCCESS` (resolves to `SQL_C_TYPE_DATE` / `SQL_C_TYPE_TIME` / `SQL_C_TYPE_TIMESTAMP`) | host-local (SDK) |
| `bind_parameter_input_default_guid_and_interval` | `SQL_C_DEFAULT` | `SQL_GUID` / `SQL_INTERVAL_YEAR` | 16 / 0, 32 / 0 | a GUID / `INTERVAL '1' YEAR` | `SQL_SUCCESS` for both: `SQL_GUID` resolves to `SQL_C_GUID` (D12) and `SQL_INTERVAL_YEAR` resolves to `SQL_C_INTERVAL_YEAR` (D13) | host-local (SDK) |
| `bind_parameter_input_default_unknown_sql_type` | `SQL_C_DEFAULT` | 1234 | 10 / 0 | 1 | `SQL_ERROR` / `HY004` (invalid SQL type at bind) | host-local (SDK) |
| `bind_parameter_input_character_interval_year` | `SQL_C_CHAR` | `SQL_INTERVAL_YEAR` | 32 / 0 | `INTERVAL '1' YEAR` | `SQL_SUCCESS` (target literal text sent) | host-local (SDK) / mock sidecar |
| `bind_parameter_input_character_interval_overflow` | `SQL_C_CHAR` | `SQL_INTERVAL_YEAR` | 32 / 0 | `INTERVAL '123' YEAR(3)` | `SQL_ERROR` / `22015` | host-local (SDK) |
| `bind_parameter_input_character_interval_invalid` | `SQL_C_CHAR` | `SQL_INTERVAL_YEAR` | 32 / 0 | `INTERVAL '1' MONTH` | `SQL_ERROR` / `22018` | host-local (SDK) |
| `bind_parameter_input_numeric_decimal` | `SQL_C_NUMERIC` | `SQL_DECIMAL` | 6 / 2 | 12.34 | `SQL_SUCCESS` (D11) | host-local (SDK) |
| `bind_parameter_input_guid_character` | `SQL_C_GUID` | `SQL_CHAR` | 36 / 0 | a GUID | `SQL_SUCCESS` (D12) | host-local (SDK) |
| `bind_parameter_input_guid_varchar` | `SQL_C_GUID` | `SQL_VARCHAR` | 36 / 0 | a GUID | `SQL_SUCCESS` (D12) | host-local (SDK) |
| `bind_parameter_input_guid_guid` | `SQL_C_GUID` | `SQL_GUID` | 16 / 0 | a GUID | `SQL_SUCCESS` (D12) | host-local (SDK) |
| `bind_parameter_input_numeric_date_undefined` | `SQL_C_NUMERIC` | `SQL_TYPE_DATE` | 10 / 0 | 12.34 | `SQL_ERROR` / `07006` | host-local (SDK) |
| `bind_parameter_input_guid_integer_undefined` | `SQL_C_GUID` | `SQL_INTEGER` | 10 / 0 | a GUID | `SQL_ERROR` / `07006` | host-local (SDK) |
| `bind_parameter_input_data_at_execution_deferred` | `SQL_C_CHAR` | `SQL_VARCHAR` | 20 / 0 | indicator `SQL_DATA_AT_EXEC` | `SQL_NEED_DATA` (input in parts; then `SQLParamData`/`SQLPutData`) | host-local (SDK) |
| `bind_parameter_input_data_at_execution_undefined_pair` | `SQL_C_NUMERIC` | `SQL_TYPE_DATE` | 10 / 0 | indicator `SQL_DATA_AT_EXEC`, then a 19-byte `SQL_NUMERIC_STRUCT` | `SQL_ERROR` / `07006` at the final `SQLParamData`, no frame | host-local (SDK) |

`SQLNumParams` is host-local and counts the `?` parameter markers in the text a
successful prepare stored, skipping string literals, double-quoted identifiers,
and `--`/`/* */` comments (`[` is ordinary text); bindings do not change the
count.
`SQLDescribeParam` is sidecar-backed: the host forwards a
`describe_param` request and the sidecar parses the statement's markers. A
successful `SQLExecDirect` keeps its execution state describable while the
cursor is live, so the sidecar parses the directly executed text exactly as it
parses a prepared statement's text. The function is `HY010` before any
`SQLPrepare`/`SQLExecDirect`, after `SQLCloseCursor` or
`SQLFreeStmt(SQL_CLOSE)` returns a directly executed statement to idle, and
after a failed `SQLExecDirect`. The mock sidecar implements that parsing so the
SDK and ABI tiers exercise the channel, and the three CSV samples parse markers
the same way for the cross-implementation tier (string literals, double-quoted
identifiers, and `--`/`/* */` comments are skipped, so a `?` inside them is
literal text; `[` is ordinary text) and substitute bound parameter values.

The SQL Server capture in `docs/test-specs/phase-0/sql-prepare.md` confirms the
marker rules the host, mock, and samples implement: `SQLNumParams` reports 1
for `customer_id = ?`, 3 for three markers, and 0 when the only `?` is inside a
string literal, a double-quoted identifier, a `--` line comment, or a `/* */`
block comment; `SQLDescribeParam` returns `07009` past the markers; a
direct execute of a marker with nothing bound is `07002`; and a following
`SQLNumParams` is `HY010` (the reference's "only after `SQLPrepare`" rule, which
the Driver Manager screens). The host enforces the reference's
fewer-bound-than-markers `07002` locally before any request on `SQLExecDirect`
and `SQLExecute`, including the array path (see "`07002` and `HY000` rules");
the sidecar retains the ordering/greater-than and per-parameter-number-array
checks.

## Output and input/output parameter write-back (this slice)

This slice implements `SQL_PARAM_OUTPUT` and `SQL_PARAM_INPUT_OUTPUT`. The
streamed kinds (`SQL_PARAM_INPUT_OUTPUT_STREAM`, `SQL_PARAM_OUTPUT_STREAM`)
accept at bind, enforce the reference's execute-time `07007` rule for kind 8,
map kind 8 to wire `input_output_type = 2` and kind 16 to `4`, and implement the
full streaming slice: the `SQL_PARAM_DATA_AVAILABLE` state machine,
`SQLGetData` on parameters, the `SQLParamData` token, `SQLMoreResults` for
streamed output, deferred bound output write-back, parameter arrays, and the
state gate while streamed output is outstanding. The detailed contract and
reference digest are in
`docs/test-specs/phase-3/sql-bind-parameter-streamed-kinds.md`. Input-only
behavior must not change.

### Wire shape and capability

- `Parameter` gains additive proto3 field `int32 input_output_type = 4`. The
  host writes `0` for `SQL_PARAM_INPUT`, `2` for `SQL_PARAM_INPUT_OUTPUT`, and
  `4` for `SQL_PARAM_OUTPUT`; absent/`0` means input. The protocol version stays
  `1`, so an old sidecar ignores the field and is treated as non-supporting.
- `OperationResponse` gains additive field `repeated OutputParameter
  output_parameters = 11`, where `OutputParameter { uint32 number = 1; Cell
  value = 2; }`. `number` is the 1-based `SQLBindParameter` number; `value` is
  the returned cell in the family of the binding's `ParameterType`.
- The hello exchange gains `bool supports_output_parameters = 8` on both
  `HelloRequest` and `HelloResponse`. The host advertises request support; a
  sidecar that advertises response support returns output records.
- A statement with an output-capable binding (`SQL_PARAM_OUTPUT`,
  `SQL_PARAM_INPUT_OUTPUT`) or a streamed-kind binding
  (`SQL_PARAM_INPUT_OUTPUT_STREAM`, `SQL_PARAM_OUTPUT_STREAM`) against a
  sidecar that did **not** advertise
  `HelloResponse.supports_output_parameters` is `SQL_ERROR`/`HYC00` at
  `SQLExecute`/`SQLExecDirect`, checked **before any execute frame** (and for
  streamed kinds after the kind-8 `07007` check and before the DAE path).
  Input-only statements never perform this check.

### Bind rules

- `SQL_PARAM_INPUT_OUTPUT` validates exactly like `SQL_PARAM_INPUT`.
- A null `StrLen_or_IndPtr` with a non-null `ParameterValuePtr` is accepted at
  implementation for `SQL_PARAM_INPUT` and `SQL_PARAM_INPUT_OUTPUT`: the
  reference assumes every input value is non-NULL and that character and binary
  data is null-terminated. Its `HY009` row excepts `SQL_PARAM_OUTPUT` and the
  combination table says that indicator is "Ignored at input", so the same null
  indicator with a non-null output value is accepted for `SQL_PARAM_OUTPUT` as
  well. At `SQLExecDirect`/`SQLExecute` the binding is read as a non-NULL
  value: `SQL_C_CHAR`/`SQL_C_WCHAR` data is read to its NUL terminator
  (`SQL_NTS`) and a fixed-size C type at its C size, the rule `SQLBindCol`
  already applies for a null indicator (`bound_column_value` in
  `sdk/src/odbc/convert/parameter.rs`).
- A null `ParameterValuePtr` with an ordinary indicator (neither
  `SQL_NULL_DATA` nor a data-at-execution marker) is `HY009`. The reference's
  `HY009` covers both null pointers and is otherwise silent, so this answer is
  host-defined and `bind_parameter_null_value_ordinary_indicator` stays
  `PENDING_REPLAY` (recorded in `docs/archive/deferred.md`).
- `SQL_PARAM_OUTPUT` may bind `ParameterValuePtr` and `StrLen_or_IndPtr` **both**
  null; the output value is then discarded. The both-null case is the only
  `SQL_PARAM_OUTPUT` discard rule.
- `SQLBindParameter` sends no frame for any kind.

### Write-back rules

After a successful (`SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`) execute reply, the
host processes `output_parameters` in ascending `number` order:

- For each returned record, convert the cell from its SQL type to the binding's
  C type with the existing `SQLGetData` SQL-to-C matrix, honoring
  `BufferLength`. A returned number with no binding is ignored.
- A NULL cell, or an absent record for a bound output parameter, sets
  `SQL_NULL_DATA` and leaves the data buffer untouched.
- A NULL cell, or an absent record for a bound output parameter, when that
  binding's `StrLen_or_IndPtr` is a null pointer while `ParameterValuePtr` is
  non-null, is `SQL_ERROR`/`22002` (the reference's "Indicator variable required
  but not supplied" row): there is no indicator buffer to receive
  `SQL_NULL_DATA`, so the host writes nothing. This applies to
  `SQL_PARAM_OUTPUT` and `SQL_PARAM_INPUT_OUTPUT`. The both-null
  `SQL_PARAM_OUTPUT` discard remains `SQL_SUCCESS`, and a non-NULL returned
  value with a null indicator still writes the value and succeeds.
- Character targets write at most `BufferLength` bytes including the terminator
  and report the untruncated converted byte length (excluding the terminator) in
  the indicator; truncation is `SQL_SUCCESS_WITH_INFO`/`01004`.
- Fixed targets write exactly the C type's size (ignoring `BufferLength`) and
  report that size.
- The write-back gate does not reject a C target by class; `to_c::convert`
  decides every target against the SQL-to-C matrix, including
  `SQL_C_BINARY`, `SQL_C_NUMERIC`, `SQL_C_GUID`, the interval C types, and
  `SQL_C_DEFAULT`. `SQL_C_DEFAULT` resolves to the default C type of the
  binding's SQL type before classification (`HYC00` only when that SQL type has
  no default C type).
- Conversion SQLSTATEs match `SQLGetData`: a pair the SQL-to-C matrix does not
  define is `07006`, a defined-but-deferred pair (for example exact numeric to
  a single-field interval C target, the D3 policy decline) is `HYC00`,
  whole-digit loss is `22003`, fractional truncation is `01S07`, and right
  truncation is `01004`. The execute return is `SQL_ERROR` for the error states
  and `SQL_SUCCESS_WITH_INFO` for `01004`/`01S07`; the reply's result and page
  are still installed for a warning. An output conversion into a fixed target
  writes exactly the C type's size; `SQL_C_NUMERIC` writes the 19-byte
  `SQL_NUMERIC_STRUCT` with precision 38 (the driver default), scale 0, the
  sign byte, and the 16-byte little-endian magnitude; `SQL_C_GUID` the 16-byte
  `SQLGUID`; and an interval C target the 28-byte `SQL_INTERVAL_STRUCT`.
- A failed reply (`SQL_ERROR`) writes no output parameter: every bound data
  buffer and indicator is left untouched.
- `SQL_PARAM_OUTPUT` with both pointers null discards the returned value.

### Sidecar convention (mock and the Java sample)

The mock and the Java sample (`samples/java-sample/`, the strict-acceptance
sidecar that replays the golden set) return deterministic, type-correct output
values over `output_parameters`. The Rust and C# starters are reduced: they
advertise `supports_output_parameters` but return no output records, and they
do not run the function replay.

- Marker alignment (mock and Java sample): when the number of bound parameters
  equals the number of `?` markers and the bound numbers are contiguous from 1,
  each binding aligns with its marker by number; an output-only binding
  (`SQL_PARAM_OUTPUT`) carries no input value and leaves its marker as `?`.
  Otherwise, only input-capable parameters (`SQL_PARAM_INPUT`, absent/`0`, or
  `SQL_PARAM_INPUT_OUTPUT`) take part in `?` marker substitution and the
  marker-count check, and a mismatch is `07002`. The fewer-bound-than-markers
  single-row case is now enforced host-locally before any request (see
  "`07002` and `HY000` rules"); the sidecar's check is retained for the
  ordering/greater-than cases and the array per-parameter-number mismatch.
- After a successful execute reply, the mock and the Java sample return one
  `OutputParameter` per output-capable parameter, in ascending number order. A
  failed reply carries none.
- Unless the statement text contains the case-sensitive token `OUTPUT_NULL`, the
  value is chosen by the binding's `sql_type`:
  - character family (`SQL_CHAR`, `SQL_VARCHAR`, `SQL_LONGVARCHAR`, `SQL_WCHAR`,
    `SQL_WVARCHAR`, `SQL_WLONGVARCHAR`): text `output-<number>`;
  - exact integer family (`SQL_TINYINT`, `SQL_SMALLINT`, `SQL_INTEGER`,
    `SQL_BIGINT`): integer `40 + number`;
  - `SQL_BIT`: bit true;
  - approximate numeric (`SQL_REAL`, `SQL_FLOAT`, `SQL_DOUBLE`): double `2.5`;
  - exact numeric (`SQL_DECIMAL`, `SQL_NUMERIC`): decimal `12.5`;
  - `SQL_TYPE_TIMESTAMP`/`SQL_TIMESTAMP`: the timestamp `2024-01-02 03:04:05`;
  - binary family (`SQL_BINARY`, `SQL_VARBINARY`, `SQL_LONGVARBINARY`): binary
    bytes `0x01 0x02`;
  - any other SQL type: the record is omitted (the data source returned no
    value).
- If the statement text contains `OUTPUT_NULL`, every output-capable parameter's
  record carries a NULL cell.

### Bound-value execute statement modeling (mock and Java sample)

The mock and the Java sample (`samples/java-sample/`) model the bound-value
execute statements by substituting each `?` marker with the bound value's SQL
literal and matching the substituted literal against the `customers` fixture
(Alice, Bob, Carol, Dan, Eve, Frank). The existing
`select name from customers where customer_id = ?` lookup is joined by four
shapes, each matching its capture:

- `select name from customers where name = ?` — text equality predicate; the
  substituted literal matches the customer name (Alice, Bob, Carol, Dan, Eve,
  Frank). The capture binds `SQL_C_CHAR` `"Alice"` as `SQL_VARCHAR(5)` and
  fetches `Alice` (indicator 5).
- `select name from customers where created_at = ?` — timestamp equality
  predicate; the substituted literal matches the customer's `created_at`
  (Alice is `2023-01-15 10:30:00`). The capture binds `SQL_C_TYPE_TIMESTAMP`
  `2023-01-15 10:30:00` as `SQL_TYPE_TIMESTAMP` and fetches `Alice`.
- `select name from customers where cast(created_at as date) = ?` — date-cast
  predicate; the substituted timestamp literal matches the date part. The
  capture binds `SQL_C_TYPE_DATE` `2023-01-15` as `SQL_TYPE_TIMESTAMP`
  (midnight) and fetches `Alice`.
- `{call usp_parameter_echo(?, ?)}` — echo procedure: output parameter 2 is
  input parameter 1 + 1 (input 3 returns 4). The setup
  `create procedure dbo.usp_parameter_echo @in int, @out int output as begin set nocount on; set @out = @in + 1; end`
  and `drop procedure dbo.usp_parameter_echo` are setup DDL (`role: "setup"`,
  skipped by the matcher). The capture binds input 3 and output/input-output
  parameter 2 and reads output 4 (`04000000`, indicator 4).

The Java sample (`samples/java-sample/`) models the same three predicates
(`name = ?`, `created_at = ?`, `cast(created_at as date) = ?`) and the
`{call usp_parameter_echo(?, ?)}` echo procedure (output parameter 2 = input
parameter 1 + 1), with the create/drop procedure setup DDL as non-queries and
the output-only marker alignment above, so `replay-java` and `lifecycle-java`
stay green under `--strict-acceptance`.

The date/time-target scenarios (`bind_parameter_execute_date` and
`bind_parameter_execute_time`) stop at the SQLSRV32 `HYC00` bind, so the
`cast(created_at as time) = ?` shape is not exercised by a capture and stays
`PENDING_REPLAY`.

## Cross-implementation parameter scenario

The function and query baselines carry no `?` marker, so `--replay` and
`--queries` never bind a parameter. `test-data/expected/parameter-baselines.json`
is a hand-authored, schema-version-1 fixture for a new `--parameters` tier. It
is not a SQL Server capture and does not touch `function-baselines.json` or
`query-baselines.json`.

The reference basis is the existing digest above; no new reference page was
fetched. The C to SQL: Character table governs `SQL_C_CHAR` to `SQL_INTEGER`,
and the ColumnSize/DecimalDigits argument rules say both are ignored for other
data types, so the captured `10`/`0` values are inert here.

### File format

The document is `{ "schemaVersion": 1, "cases": [...] }`. Each case has:

| Field | Type | Meaning |
|---|---|---|
| `name` | string | unique case name, printed by the tier |
| `sql` | string | statement text, one `?` per parameter |
| `ordered` | bool | row-order comparison, same meaning as `query-baselines.json` |
| `parameters` | array | input bindings, each applied as `SQL_PARAM_INPUT` |
| `columns` | string[] | result column names; the tier uses the count |
| `rows` | string[][] | expected text cells, one array per row |

Each parameter object is:

| Field | Type | Meaning |
|---|---|---|
| `number` | integer | 1-based `SQLBindParameter` parameter number |
| `valueType` | integer | ODBC C type id (`SQL_C_CHAR` = 1, `SQL_C_WCHAR` = -8) |
| `parameterType` | integer | ODBC SQL type id (`SQL_INTEGER` = 4) |
| `columnSize` | integer | `SQLBindParameter` *ColumnSize* |
| `decimalDigits` | integer | `SQLBindParameter` *DecimalDigits* |
| `value` | object | exactly one typed variant; `{ "text": "3" }` today |

The typed `value` names the C value's kind so the runner builds the buffer from
the value itself, not from a placeholder: `text` is encoded in the active code
page (UTF-16LE for `SQL_C_WCHAR`) plus a trailing NUL, the indicator is the byte
length without the NUL, and `BufferLength` includes the NUL. Other variants
(`integer`, `double`, `bit`, `timestamp`, `binary`) can be added when a case
needs them; this fixture uses only `text`.

### Cases and oracle

| Case | Bound value | Expected |
|---|---|---|
| `customer_lookup_carol` | `SQL_C_CHAR "3"` -> `SQL_INTEGER`, ColumnSize 10, digits 0 | one row `["Carol"]` |
| `customer_lookup_frank` | `SQL_C_CHAR "6"` -> `SQL_INTEGER`, ColumnSize 10, digits 0 | one row `["Frank"]` |

Both use `select name from customers where customer_id = ?`, the one
parameterized shape the mock special-cases (`customer_id_literal`) and every
CSV sample substitutes. The second case returns `Carol` if an implementation
reuses the first binding, so it catches a shared or cached value.

The oracle is the captured `customer_types` case in
`test-data/expected/query-baselines.json`: its `customer_id` 3 row has `name`
`Carol` and its `customer_id` 6 row has `name` `Frank`, consistent with
`test-data/customers.csv`. The capture tool was neither run nor modified.

### Runner contract

`--parameters` is a new flag alongside `--replay` and `--queries`; those two
tiers are unchanged. For each case the runner allocates the environment (with
`SQL_ATTR_ODBC_VERSION` set to `SQL_OV_ODBC3`), connects (`DSN=parameters;`),
allocates a statement, binds each parameter with `SQL_PARAM_INPUT`, executes
with `SQLExecDirect`, then uses the `--queries` fetch loop and
`SQLGetData(SQL_C_CHAR, 256)` part-read. Rows compare with
`query_baselines::compare_rows(&actual, &case.expected, case.ordered)`, the
same numeric (`1e-9` tolerance), boolean, and exact-text rules as `--queries`.

The tier runs against the in-process CSV server (no `--sidecar`), the mock
sidecar through a new `test-harness/tests/parameter_baseline_replay.rs`, and
every command from repeated `--sidecar` arguments or
`FLEX_ODBC_CONFORMANCE_SIDECARS`, in both `--library` and `--dll` modes. Like
`--queries`, it combines with `--replay`/`--queries`, is rejected with `--dm`,
and does not modify `REQUIRED_SCENARIOS`, the golden set, or `PENDING_REPLAY`.

## Host rule: ParameterNumber host cap (`07009`)

*ParameterNumber* is `SQLUSMALLINT` (0..=65535), but the APD and IPD
`SQL_DESC_COUNT` headers are `SQLSMALLINT`, so the host caps a bindable parameter
index at `SQLSMALLINT::MAX` (32767). The reference fixes no maximum
*ParameterNumber* and defines no SQLSTATE for a value above the `SQL_DESC_COUNT`
representable range, so this is a host policy bound, not a captured deviation
(memory-audit finding M3).

- A bind at `ParameterNumber` 1..=32767 succeeds and grows the APD and IPD
  record lists to that parameter.
- A bind at `ParameterNumber` above 32767 (for example 32768 or 65535) is
  `SQL_ERROR`/`07009` and neither record list grows, so one high bind does not
  allocate a 65535-record APD/IPD pair. The number gate runs before the kind and
  type checks, so the state is `07009` rather than `HY105`/`HY003`/`HY004`.
- A failed bind leaves every earlier binding and both `SQL_DESC_COUNT` headers
  unchanged (the reference's failed-bind rule above).
- `07009` is the reference's invalid-descriptor-index state for this function
  (its table row names only "less than 1"); the host extends that state to a
  number above the representable `SQL_DESC_COUNT`. The alternative `HY000`
  contradicts its own description ("no implementation-specific SQLSTATE was
  defined"), and the host already reports `07009` for a number below 1.
- No capture applies: a SQL Server capture cannot exercise a 65535-parameter
  bind, and the reference is silent above the range. This adds no
  `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no baseline change, and no
  mock change. The rejection test lands with the implementation commit: the unit
  `descriptor.rs::bind_parameter_rejects_a_parameter_number_above_the_host_cap`
  pins the record-list non-growth and the inclusive 32767 boundary, and the SDK
  test `bind_parameter_rejects_a_parameter_number_above_the_host_cap` in
  `test-harness/tests/statement_bind_parameter.rs` pins `SQL_ERROR`/`07009` for
  32768 and 65535 and unchanged APD/IPD counts after an earlier in-range bind.

## Parameter arrays and multi-row execute (ADR 0029)

This section pins the full ADR 0029 contract for the `parameter-arrays` task
(Slices 1–4). It is spec-only in this fixture commit: no SQL Server capture,
no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no baseline change,
no golden-list entry, and no `PENDING_REPLAY` entry. The reference decides
behavior and SQLSTATEs; the mock is the backend. The interim Slice 1 `HYC00`
gate for data-at-execution and output-capable arrays is not final behavior:
the task implements Slice 3, so the final behavior is the full array path.

### Host-owned parameter-array attributes

The six `SQL_ATTR_PARAM*` attributes move from forwarded to host-owned APD/IPD
header state (amending ADR 0012 decision 3), sharing the descriptor header
store the host already owns:

| Statement attribute | Id | Descriptor header field | Descriptor |
| --- | --- | --- | --- |
| `SQL_ATTR_PARAM_BIND_OFFSET_PTR` | 17 | `SQL_DESC_BIND_OFFSET_PTR` | APD |
| `SQL_ATTR_PARAM_BIND_TYPE` | 18 | `SQL_DESC_BIND_TYPE` | APD |
| `SQL_ATTR_PARAM_OPERATION_PTR` | 19 | `SQL_DESC_ARRAY_STATUS_PTR` | APD |
| `SQL_ATTR_PARAM_STATUS_PTR` | 20 | `SQL_DESC_ARRAY_STATUS_PTR` | IPD |
| `SQL_ATTR_PARAMS_PROCESSED_PTR` | 21 | `SQL_DESC_ROWS_PROCESSED_PTR` | IPD |
| `SQL_ATTR_PARAMSET_SIZE` | 22 | `SQL_DESC_ARRAY_SIZE` | APD |

Validation and storage:

- `SQL_ATTR_PARAMSET_SIZE` accepts `1..=MAX_ROW_ARRAY_SIZE` (65,535); 0 or a
  larger value is `SQL_ERROR`/`HY024` and leaves the stored value unchanged.
  The descriptor `SQL_DESC_ARRAY_SIZE` keeps its existing 0-allowed behavior
  (0 is treated as one row at execute, phase-10 4.9).
- `SQL_ATTR_PARAM_BIND_TYPE` accepts `SQL_PARAM_BIND_BY_COLUMN` (0) or a
  non-negative row size; a negative value is `SQL_ERROR`/`HY024` (matching
  `SQL_ATTR_ROW_BIND_TYPE`).
- The four pointer attributes store the application's address; a null pointer
  is allowed: `SQL_ATTR_PARAM_BIND_OFFSET_PTR` null means no offset,
  `SQL_ATTR_PARAM_OPERATION_PTR` null means every set proceeds,
  `SQL_ATTR_PARAM_STATUS_PTR` null means no status values are written, and
  `SQL_ATTR_PARAMS_PROCESSED_PTR` null means no processed count is written.
- `SQLGetStmtAttr` output widths: `SQLULEN` for `SQL_ATTR_PARAM_BIND_TYPE` and
  `SQL_ATTR_PARAMSET_SIZE`; `SQLULEN *` for `SQL_ATTR_PARAM_BIND_OFFSET_PTR`
  and `SQL_ATTR_PARAMS_PROCESSED_PTR`; `SQLUSMALLINT *` for
  `SQL_ATTR_PARAM_OPERATION_PTR` and `SQL_ATTR_PARAM_STATUS_PTR`. A null output
  pointer writes nothing and succeeds.
- The APD/IPD header fields keep their existing `SQLSetDescField`/
  `SQLGetDescField` behavior: `SQL_DESC_ARRAY_SIZE` on the IPD is `HY091`;
  `SQL_DESC_BIND_TYPE` and `SQL_DESC_BIND_OFFSET_PTR` are application-descriptor
  only; `SQL_DESC_ARRAY_SIZE` allows 0 and caps at 65,535; the statement
  attribute and the descriptor header are the same store (setting
  `SQL_ATTR_PARAMSET_SIZE` updates the APD `SQL_DESC_ARRAY_SIZE` and vice
  versa; setting `SQL_ATTR_PARAM_STATUS_PTR` updates the IPD
  `SQL_DESC_ARRAY_STATUS_PTR`; setting `SQL_ATTR_PARAMS_PROCESSED_PTR` updates
  the IPD `SQL_DESC_ROWS_PROCESSED_PTR`).
- `rows_processed_width` tag: the IPD header stores a width tag for
  `SQL_DESC_ROWS_PROCESSED_PTR`: `SQLULEN` when set through
  `SQL_ATTR_PARAMS_PROCESSED_PTR`, `SQLUINTEGER` when set through
  `SQLSetDescField(SQL_DESC_ROWS_PROCESSED_PTR)` on the IPD, and the host
  writes that width at execute. The existing IRD `SQL_DESC_ROWS_PROCESSED_PTR`
  (`SQL_ATTR_ROWS_FETCHED_PTR`, `SQLULEN *`) is unchanged.
- The host validates, stores, and reads back these attributes host-locally; the
  sidecar never sees them. The mock and the Java sample keep the six ids in
  the sidecar's forwarded `HYC00` group (an old host that still forwards them
  sees `HYC00` as before; the new host never forwards them). The Rust and C#
  CSV starters return `HYC00` for every statement attribute (unchanged).

### Capability bits and gates

- `HelloRequest.supports_parameter_arrays = 16` (the host can send `values`;
  set unconditionally; an old sidecar ignores it) and
  `HelloResponse.supports_parameter_arrays = 22` (the sidecar can execute a
  value list and return `parameter_rows`). No `PROTOCOL_VERSION` bump.
- Set-time gate: `SQLSetStmtAttr(SQL_ATTR_PARAMSET_SIZE)` with a value above
  one against a sidecar that did not advertise
  `HelloResponse.supports_parameter_arrays` returns `SQL_ERROR`/`HYC00` and
  leaves the stored value unchanged (the reference's support probe: "A driver
  supports arrays of parameters if it is possible to set the
  SQL_ATTR_PARAMSET_SIZE statement attribute to a value greater than 1").
  With the capability the set succeeds and stores the value.
- Execute-time gate: a descriptor-set `SQL_DESC_ARRAY_SIZE` above one with a
  bound parameter against a sidecar without the capability is
  `SQL_ERROR`/`HYC00` before any request. With the capability the array
  executes. With no bound parameter the size is ignored (`SQL_SUCCESS`, the
  reference's "ignored when there is no bound parameter"), fixing the
  forwarded-policy gap.
- The host sends `values` only when the sidecar advertised the response bit; a
  sidecar without it never receives `values`. A sidecar that receives `values`
  without the host's request bit rejects with `HY000`.
- `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS` withholds the mock's response bit
  (the `MOCK_SIDECAR_WITHHOLD_CANCEL` pattern).

### Wire shape

- `Parameter` (`proto/statement.proto`) gains additive field
  `repeated Cell values = 5`. `value` (field 3) stays the single-row value. A
  request carries either `value` or `values` for a parameter number, never
  both. `values` is present only when the statement's parameter-set size is
  above one, at least one parameter is bound, and the sidecar advertised
  `supports_parameter_arrays`; `value` is then absent. One cell per set to
  execute, in ascending set order; sets the application marked
  `SQL_PARAM_IGNORE` are omitted and the host maps the reply's dense per-row
  results back to the original set numbers.
- `OperationResponse` (`proto/driver.proto`) gains additive field
  `repeated ParameterRowResult parameter_rows = 13`, and `proto/driver.proto`
  gains `message ParameterRowResult` after `OperationStatus`:
  `row_number = 1` (uint32, 1-based set number in the request's value list),
  `success = 2` (bool), `sql_state = 3` (string), `error_message = 4`
  (string), `status = 5` (`OperationStatus`), `output_parameters = 6`
  (`repeated OutputParameter`), `diagnostics = 7` (`repeated Diagnostic`).
  `ParameterRowResult` lives in `proto/driver.proto` because it uses
  `OperationStatus` and `driver.proto` already imports `statement.proto` and
  `diagnostic.proto`; placing it in `statement.proto` would create a circular
  import. Per-set row counts are not on `ParameterRowResult`: the batch queue
  (`more_results`/`SQLRowCount`) is authoritative for them.
- The top-level `OperationResponse` carries the overall outcome (`success`,
  `status`, `sql_state`, `error_message`, `diagnostics`) and the first set's
  `result`/`page`/`affected_rows`. `parameter_rows` carries one record per
  executed set, dense, in the order the sets were sent. The sidecar executes
  sets in ascending order and stops at the first error set by default (the
  reference leaves this data source-specific); a backend that can continue may
  do so, and the reply's `parameter_rows` length and top-level status tell the
  host which case applied.
- All sets succeed: `success = true`, `status = SUCCESS` (or
  `SUCCESS_WITH_INFO` if any set warned); each `ParameterRowResult` carries
  its own `success`/`status`/`sql_state`/`diagnostics`.
- Some sets fail and processing continues: `success = true`, `status =
  SUCCESS_WITH_INFO`; the failed sets' records carry `success = false`,
  `status = ERROR`, and their `sql_state`/`error_message`/`diagnostics`.
- Processing stops on an error: `success = false`, `status = ERROR`,
  `sql_state`/`error_message`/`diagnostics` carry the stopping error, and
  `parameter_rows` carries the sets processed so far, including the error set.
- Bounds: the sidecar caps each `ParameterRowResult.diagnostics` at 16 records
  (the host's `MAX_RECORDS`), and checks the encoded reply size before
  executing each set; it stops before the set whose record would exceed
  `MAX_MESSAGE_SIZE`, returning a partial array with the top-level `HY000` and
  the sets processed so far. The unreported sets were not executed and get
  `SQL_PARAM_UNUSED`; the host writes the statuses and processed count for the
  reported sets. The sidecar's batch queue holds at most one queued item per
  set after the first; the host caps the set count at `MAX_ROW_ARRAY_SIZE`
  (65,535); the sidecar may cap the queue at the same bound and reject a
  larger request with `HY000`.

### Operation array

The host applies the operation array (`SQL_ATTR_PARAM_OPERATION_PTR` / APD
`SQL_DESC_ARRAY_STATUS_PTR`) host-side:

- A set whose entry is `SQL_PARAM_IGNORE` (1) or one of the row-status ignore
  values (`SQL_ROW_DELETED` 1, `SQL_ROW_UPDATED` 2, `SQL_ROW_ERROR` 5) is
  skipped and gets `SQL_PARAM_UNUSED` in the status array.
- A set whose entry is `SQL_PARAM_PROCEED` (0) or one of the row-status
  proceed values (`SQL_ROW_SUCCESS` 0, `SQL_ROW_SUCCESS_WITH_INFO` 6,
  `SQL_ROW_ADDED` 4) proceeds.
- Any other value (including `SQL_ROW_NOROW` 3 and an unrecognized value)
  proceeds, matching the null-pointer default; the reference defines no error
  for an out-of-set operation-array value.
- The mapping is the `SQLBindParameter` "Ignoring a Set of Parameters" rule;
  the `SQL_ROW_DELETED`/`SQL_PARAM_IGNORE` and
  `SQL_ROW_SUCCESS`/`SQL_PARAM_PROCEED` numeric collisions are harmless because
  both values in each pair mean the same thing.
- The host sends only the proceeded sets, in ascending original set order, and
  keeps the mapping from wire index to original set number. The host computes
  each set's buffer address (`Bound Address + ((Row Number - 1) * Structure
  Size) + Offset`), reads the C value, indicator, and octet-length per set,
  and converts C→SQL per set with the existing conversion matrix (ADR 0004).
- All-ignored case: when every set is ignored, the host sends no request,
  returns `SQL_SUCCESS`, writes the processed count 0, and writes
  `SQL_PARAM_UNUSED` for every set. An empty `values` list is forbidden
  (`HY000`).

### Status array and processed count

- Status array (`SQL_ATTR_PARAM_STATUS_PTR` / IPD `SQL_DESC_ARRAY_STATUS_PTR`)
  is written host-side from `parameter_rows` and the operation array. Values:
  `SQL_PARAM_SUCCESS` (0), `SQL_PARAM_SUCCESS_WITH_INFO` (1),
  `SQL_PARAM_ERROR` (2), `SQL_PARAM_UNUSED` (3),
  `SQL_PARAM_DIAG_UNAVAILABLE` (4). A null pointer writes nothing. Ignored
  sets get `SQL_PARAM_UNUSED`; a set with a warning gets
  `SQL_PARAM_SUCCESS_WITH_INFO`; a failed set gets `SQL_PARAM_ERROR`; a set
  the sidecar did not report because processing stopped before it gets
  `SQL_PARAM_UNUSED` (the reference's "SQL_PARAM_UNUSED is entered when a
  parameter has not been used because an error occurred in an earlier
  parameter that forced SQLExecute or SQLExecDirect to abort").
- Processed count (`SQL_ATTR_PARAMS_PROCESSED_PTR` / IPD
  `SQL_DESC_ROWS_PROCESSED_PTR`) is written host-side at the width tag:
  - the number of sets processed including error sets on
    `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`;
  - 0 on `SQL_NO_DATA`;
  - the error set's original set number on a partial array (`SQL_ERROR` after
    processing stopped);
  - the set number needing data on `SQL_NEED_DATA`;
  - 0 on a pre-execution error with no row (`07002`, `HY000`);
  - the failing set's original set number on a host-side conversion error in a
    set.
  The reference says the buffer contents are undefined unless the call returns
  `SQL_SUCCESS` or `SQL_SUCCESS_WITH_INFO` (and `SQL_NO_DATA` sets 0); the 0
  on a pre-execution error is a host choice within that "undefined". A null
  pointer writes nothing.

### Pre-validation

The host pre-validates all proceeded sets before the request. A conversion
error in set k is `SQL_ERROR` with the existing conversion SQLSTATE and
`SQL_DIAG_ROW_NUMBER` set to the original set number k; no request is sent,
and the processed count is k (the reference's "sets the row number variable to
the number of the row containing the error"). The status array is not written
(no set executed). The per-set `SQL_PARAM_ERROR`/`SQL_SUCCESS_WITH_INFO` model
applies to execution errors the sidecar reports.

### `07002` and `HY000` rules

- **`07002` (COUNT field incorrect).** The host enforces the reference's
  fewer-bound-than-markers direction locally before any round trip on
  `SQLExecDirect`/`SQLExecDirectW` and `SQLExecute`, including the array path:
  it counts `?` markers in the normalized query with the same scan
  `SQLNumParams` uses (literals, double-quoted identifiers, and `--`/`/* */`
  comments skipped; `[` is ordinary text) and compares against the distinct APD parameter numbers
  (all kinds, including output-only and data-at-execution bindings; an
  output-only binding occupies a marker position, as in
  `{call usp_parameter_echo(?, ?)}`). When bound count < marker count the call
  is `SQL_ERROR`/`07002` with no request, the statement execution state
  unchanged, no status entries written, and the processed count set to 0 (a
  pre-execution error). A data-at-execution binding counts as bound: 1 marker
  + 1 DAE binding still returns `SQL_NEED_DATA`; 2 markers + 1 DAE binding is
  `07002` before the DAE sequence starts. An output-only binding on a query
  with no markers still succeeds (the reference's `07002` "greater than" clause
  excludes `SQL_PARAM_OUTPUT`). The sidecar keeps the ordering/greater-than and
  per-parameter-number checks (the number of parameter numbers carrying
  `value` or `values` against the `?` marker count) before executing any set; a
  sidecar mismatch is `07002` with no `parameter_rows` (no set executed), no
  status entries, and processed count 0. The count is per parameter number, not
  per set. The host does not implement the greater-than direction,
  numbering/order alignment, or contiguity checks.
- **`HY000` (malformed request).** The sidecar rejects with `HY000` before
  executing any set when a `Parameter` carries both `value` and `values`;
  `values` is present on a sidecar that did not advertise
  `supports_parameter_arrays`; `values` lists have differing lengths across
  parameter numbers (a ragged array); `values` is present on an output-only
  parameter; a `values` list is empty; or the request's total parameter bytes
  exceed the message bound (the host rejects this before enqueue). The host
  writes no status entries and sets the processed count to 0.
- **Parameter budget.** The host checks the running encoded size per set
  during conversion and aborts with `HY090` (the existing
  `ConvertError::invalid_length` budget path) before materializing the full
  list; the final `Request::encoded_len() <= MAX_MESSAGE_SIZE` check is
  `HY000` (the existing rule). The host reserves the envelope and query
  overhead in the parameter budget and caps the total parameter bytes at
  `MAX_MESSAGE_SIZE - reserve`.
- **`HY000` (malformed reply).** The host treats a reply as malformed
  (`HY000`, statement state unchanged) when `parameter_rows` is present on a
  non-array execute; a `row_number` is 0 or out of range; a `row_number` is
  duplicated; a `status` is outside the defined set; the list is longer than
  the number of sets sent; or the top-level reply claims success (`success =
  true`, `status = SUCCESS`/`SUCCESS_WITH_INFO`) while the list is shorter
  than the number of sets sent. A non-empty short `parameter_rows` list on a
  top-level error (`success = false`, `status = ERROR`) is a valid partial
  array: the host writes the statuses for the reported sets and sets the
  processed count to the error set's original set number (the last reported
  set's original set number). An empty `parameter_rows` with a top-level
  `07002`/`HY000` is a pre-execution error (no set executed, processed count
  0, no status entries). A reply-size partial array (the sidecar stopped
  before the set whose record would exceed `MAX_MESSAGE_SIZE`, top-level
  `HY000`) is handled like the partial array: the host writes the statuses and
  processed count for the reported sets and `SQL_PARAM_UNUSED` for the
  unreported sets.
- **Partial array.** A partial array is the reference's "processing stopped at
  an error set" case: the reply carries the sets processed so far (including
  the error set), the top-level error, and the host writes the status array
  for those sets and the processed count to the error set's original set
  number. The host writes `SQL_PARAM_UNUSED` for the unprocessed sets (the
  reference's `SQL_PARAM_UNUSED` rule).

### Per-row diagnostics

The host posts the reply's per-row diagnostics with `SQL_DIAG_ROW_NUMBER` set
to the original set number (the parameter set number) and
`SQL_DIAG_COLUMN_NUMBER` set to the parameter number in the set of parameters
when determinable, else `SQL_COLUMN_NUMBER_UNKNOWN`; `SQL_NO_ROW_NUMBER`/
`SQL_NO_COLUMN_NUMBER` mean not associated (the `SQLGetDiagField`
definitions). The host caps retained records at `MAX_RECORDS = 16` (the
existing rule). The top-level diagnostic is posted for a statement-level
error. `Diagnostic` already carries `row_number = 4` and `column_number = 5`
(`proto/diagnostic.proto`).

### Per-set results and row counts through the batch queue

For `SQL_PAS_BATCH`/`SQL_PARC_BATCH`, the sidecar enqueues one batch item per
set after the first (a result set, a row count, or an error) in set order; the
top-level `OperationResponse` carries the first item; `more_results` steps
through the rest; `fetch` pages within a result set. The host's
`SQLMoreResults`/`SQLRowCount` wire behavior is unchanged; the host tracks the
set index for `SQL_DIAG_ROW_NUMBER` and the status array. An error batch item
is an `OperationResponse` with `success = false`, `status = ERROR`, and the
set's `sql_state`/`error_message`/`diagnostics`; the host's `SQLMoreResults`
maps it through the reply (`SQL_ERROR` with the set's diagnostic and
`SQL_DIAG_ROW_NUMBER` set to the set's original set number), and a subsequent
`SQLMoreResults` continues to the next item if the sidecar enqueued one (the
sidecar decides whether processing stopped). The exact return code is pinned
here: `SQLMoreResults` returns `SQL_ERROR` for the error item, and a subsequent
`SQLMoreResults` returns `SQL_SUCCESS` for the next item (or `SQL_NO_DATA` at
the end). `SQLRowCount` after `SQLMoreResults` reports the current set's
count; after a zero-row intermediate searched DML, `SQLRowCount` is the
reference's `SQL_NO_DATA` (the existing rule).

### Output parameters per set

The host writes each set's `output_parameters` back into the bound buffers at
that set's address (row-wise/column-wise plus offset), with the existing
SQL→C matrix; a null or absent value sets `SQL_NULL_DATA`. The
output-capability check (`supports_output_parameters`) is unchanged and
applies per set. The top-level `OperationResponse.output_parameters` carries
the first set's output parameters; each `ParameterRowResult.output_parameters`
carries that set's output parameters.

### Data-at-execution with arrays

When a set's indicator is `SQL_DATA_AT_EXEC` or
`SQL_LEN_DATA_AT_EXEC(length)`, `SQLExecDirect`/`SQLExecute` enters the
need-data state without sending a request and returns `SQL_NEED_DATA`; the
processed pointer is set to the set number needing data (the reference: "When
the driver returns SQL_NEED_DATA, it must set the address of the row number
variable to the row for which it needs data"). `SQLParamData` returns the
scalar `ParameterValuePtr` (the array address), not an element; the
application uses the processed row number to find the element. `SQLPutData`
supplies the chunks; the final `SQLParamData` assembles the chunks per set and
executes all sets once. An error in a data-at-execution set sets the processed
pointer to the row, the status for the row to `SQL_PARAM_ERROR`, and returns
`SQL_ERROR`. The contents of the processed buffer are undefined if
`SQLExecute`, `SQLExecDirect`, or `SQLParamData` return `SQL_STILL_EXECUTING`.

### `SQLGetInfo` values

`SQL_PARAM_ARRAY_ROW_COUNTS` (id 153) and `SQL_PARAM_ARRAY_SELECTS` (id 154)
are host-local, connection-scoped values gated on the sidecar's
`supports_parameter_arrays`: `SQL_PARC_BATCH` (1) and `SQL_PAS_BATCH` (1) when
the bit is set; the current default 0 otherwise. The host reports the batch
mode because the sidecar returns per-set results and row counts. The values
are `SQLUINTEGER` (the reference's fallback default is 0L) and require an open
connection (`08003` before connect or after disconnect).

### New host constants

`SQL_PARAM_SUCCESS` (0), `SQL_PARAM_SUCCESS_WITH_INFO` (1), `SQL_PARAM_ERROR`
(2), `SQL_PARAM_UNUSED` (3), `SQL_PARAM_DIAG_UNAVAILABLE` (4),
`SQL_PARAM_PROCEED` (0), `SQL_PARAM_IGNORE` (1), `SQL_PARAM_BIND_BY_COLUMN`
(0), `SQL_PARC_BATCH` (1), `SQL_PARC_NO_BATCH` (2), `SQL_PAS_BATCH` (1),
`SQL_PAS_NO_BATCH` (2), `SQL_PAS_NO_SELECT` (3) in `sdk/src/odbc/mod.rs` (the
`SQL_ROW_*` constants already exist).

### Mock and Java sample behavior

The mock and the Java sample (`samples/java-sample/`) advertise
`HelloResponse.supports_parameter_arrays = 22`, accept
`HelloRequest.supports_parameter_arrays = 16`, handle `Parameter.values` in
substitution, and return `parameter_rows`. The Rust and C# CSV starters keep
the bit false and return `HYC00` for every statement attribute (unchanged).
The mock and Java sample keep the six ids in the forwarded `HYC00` group.

Deterministic multi-row modeling (mock and Java sample):

- `select name from customers where customer_id = ?` with values `[1, 2, 3]`
  executes three sets: set 1 returns `Alice`, set 2 `Bob`, set 3 `Carol`. The
  top-level reply carries set 1's result/page; the batch queue enqueues one
  result set per subsequent set; `parameter_rows` has three success records
  (`row_number` 1, 2, 3). `SQLMoreResults` steps to `Bob`, then `Carol`, then
  `SQL_NO_DATA`.
- `update customers set name = name where customer_id = ?` with values
  `[1, 2, 3]` executes three sets with affected rows 1, 1, 1; with values
  `[1, 2, 99]` the third set affects 0 rows (customer 99 does not exist), so
  `SQLRowCount` after the third `SQLMoreResults` is `SQL_NO_DATA` (the
  existing zero-row intermediate DML rule). The top-level reply carries set
  1's `affected_rows`; the batch queue enqueues one row count per subsequent
  set.
- `{call usp_parameter_echo(?, ?)}` with input parameter 1 values `[3, 5]`
  and output-only parameter 2 (no values) executes two sets: set 1 returns
  output parameter 2 = 4, set 2 returns 6. The top-level reply carries set 1's
  `output_parameters`; each `ParameterRowResult.output_parameters` carries
  that set's output parameter 2; the batch queue enqueues one non-query item
  per subsequent set. An input/output parameter 2 with values `[0, 0]` also
  returns 4 and 6.
- Per-set tokens: for the array path, a set whose input parameter 1 is the
  text value `FAIL`, `FAIL_CONTINUE`, or `WARN` triggers the token behavior
  before substitution:
  - `FAIL`: the set fails with `HY000` (or `MOCK_SIDECAR_SQLSTATE`), processing
    stops at that set (the default); the top-level reply is `success = false`,
    `status = ERROR`, with the stopping error; `parameter_rows` carries the
    sets processed so far including the error set; the error set's record has
    `success = false`, `status = ERROR`, `sql_state`, `error_message`, and
    diagnostics; later sets are not reported and get `SQL_PARAM_UNUSED`.
  - `FAIL_CONTINUE`: the set fails with `HY000`, processing continues; the
    top-level reply is `success = true`, `status = SUCCESS_WITH_INFO`; the
    failed set's record has `success = false`, `status = ERROR`, its
    `sql_state`/`error_message`/`diagnostics`; later sets execute.
  - `WARN`: the set succeeds with warning `01S02`; the top-level reply is
    `status = SUCCESS_WITH_INFO`; the set's record has `success = true`,
    `status = SUCCESS_WITH_INFO`, `sql_state = "01S02"`, and diagnostics.
- Malformed request rules: the mock and Java sample reject with `HY000` before
  executing any set when a `Parameter` carries both `value` and `values`;
  `values` is present without the capability; `values` lists have differing
  lengths across parameter numbers; `values` is present on an output-only
  parameter; or a `values` list is empty. A marker-count mismatch is `07002`
  per parameter number, with no `parameter_rows`. The fewer-bound-than-markers
  single-row case is now host-local (no request reaches the mock); the mock's
  own `07002` remains reachable for the ordering/greater-than cases and the
  array per-parameter-number mismatch.
- Reply-size bound: the mock and Java sample cap each
  `ParameterRowResult.diagnostics` at 16 records and stop before the set whose
  record would exceed `MAX_MESSAGE_SIZE`, returning a partial array with the
  top-level `HY000` and the sets processed so far. The batch queue holds at
  most one queued item per set after the first, capped at 65,535 sets; a
  larger request is `HY000`.
- Test hooks: `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS` withholds the response
  bit; `MOCK_SIDECAR_PARAMETER_ARRAY_MALFORMED_REPLY` selects a malformed
  reply (`non-array`, `row-zero`, `row-out-of-range`, `row-duplicate`,
  `status-invalid`, `list-too-long`, `short-success`);
  `MOCK_SIDECAR_PARAMETER_ARRAY_REPLY_LIMIT=<n>` reports the first n sets and
  returns the top-level `HY000` partial array.

### Slice mapping

- **Slice 1:** host-owned attributes, `rows_processed_width`, new constants,
  capability bits, `Parameter.values`, `OperationResponse.parameter_rows`,
  `ParameterRowResult`, capability plumbing and exhaustive literals, mock
  (including `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS`), Java sample, C#/Rust
  sample literals, server-crate literals, attribute tests, operation-array
  ignore/proceed values and the `SQL_ROW_NOROW`/unrecognized fallback.
- **Slice 2:** per-set results and row counts through the batch queue
  (`more_results`), `SQLRowCount` per set, `SQLMoreResults` stepping,
  `SQLGetInfo` `SQL_PARAM_ARRAY_ROW_COUNTS`/`SQL_PARAM_ARRAY_SELECTS` values.
- **Slice 3:** per-set output-parameter write-back; data-at-execution with
  arrays (`SQL_NEED_DATA` processed pointer, `SQLParamData` scalar token,
  per-set assembly).
- **Slice 4:** docs (`docs/developer/sidecar-guide.md`,
  `docs/developer/conformance-matrix.md`, `docs/audits/compliance/agreed-findings.md`
  C4-19, and the deferred closure owned by lane 2's
  `close-deferred-entries-lane1`).

## Scenarios

These are direct SDK conformance tests (`test-harness/tests/statement_bind_parameter.rs`),
not captured SQL Server scenarios. Each test's `SidecarConfig` runs the mock so a
stray frame would be observable.

| Scenario | Portability | What it proves |
|---|---|---|
| `bind_parameter_is_host_local_across_bind_rebind_and_null` | host-local | Bind and rebind succeed; a null `ParameterValuePtr` with `SQL_NULL_DATA` binds a NULL parameter (it does not unbind); no sidecar frame is sent. |
| `bind_parameter_argument_rules_match_the_reference` | host-local | `07009` (number < 1), `HY003`, `HY004`, `HY090`, `HY105`, `HY009` (null value with a null or ordinary indicator), `HY104` (including a negative `DecimalDigits` with the 2.x `SQL_TIME`/`SQL_TIMESTAMP` aliases as well as the 3.x time/timestamp types), `SQL_SUCCESS` for `SQL_PARAM_OUTPUT`/`SQL_PARAM_INPUT_OUTPUT` and for the streamed kinds (`SQL_PARAM_INPUT_OUTPUT_STREAM`, `SQL_PARAM_OUTPUT_STREAM`), and `SQL_SUCCESS` for a null value with a data-at-execution indicator and for a null indicator with a non-null value (input/input-output). |
| `bind_parameter_accepts_streamed_kinds_and_reports_parameter_type` | host-local | Kinds 8 and 16 bind with `SQL_DATA_AT_EXEC`; `SQL_DESC_PARAMETER_TYPE` reports 8/16 on the IPD and APD records; kind 16 binds with an ordinary length, a null indicator, and both pointers null; kind 8 with both pointers null is `HY009`; no sidecar frame is sent. |
| `streamed_input_output_parameter_with_an_input_buffer_is_07007_at_execute` | host-local | A prepared statement with kind 8 and an ordinary length, `SQL_NTS`, or a null indicator is `SQL_ERROR`/`07007` at `SQLExecute` with no frame; the prepared state survives a rebind and execute; `07007` precedes the data-at-execution path. |
| `streamed_input_output_parameter_with_an_input_buffer_is_07007_at_exec_direct` | host-local | Kind 8 with an ordinary length is `SQL_ERROR`/`07007` at `SQLExecDirect` with no frame. |
| `streamed_parameter_allowed_indicators_do_not_return_hyc00_at_execute` | host-local | Kind 8 binds with the four allowed indicators and no longer returns `HYC00`: `SQL_NULL_DATA` executes, `SQL_DEFAULT_PARAM` is `07S01`, `SQL_DATA_AT_EXEC`/`SQL_LEN_DATA_AT_EXEC(len)` enter `SQL_NEED_DATA`; kind 16 ignores its indicator (including both pointers null) and executes. |
| `streamed_parameter_allowed_indicator_exec_direct_enters_need_data` | host-local | Kind 8 with `SQL_DATA_AT_EXEC` at `SQLExecDirect` returns `SQL_NEED_DATA` (not `HYC00`), then cancels with no execute frame. |

The full streaming slice — `SQL_PARAM_DATA_AVAILABLE`, `SQLParamData` tokens,
`SQLGetData` on parameters, `SQLMoreResults` before/after streamed output,
deferred bound write-back, parameter arrays, cancel/close/drop, the state gate,
and the `SQL_GETDATA_EXTENSIONS` value 23 — is specified and listed one case
per row in `docs/test-specs/phase-3/sql-bind-parameter-streamed-kinds.md`;
its host-local cases live in
`test-harness/tests/statement_streamed_output.rs` (plus the updated
`test-harness/tests/connection_get_info.rs`).
| `bind_parameter_rejects_a_parameter_number_above_the_host_cap` | host-local | `ParameterNumber` above `SQLSMALLINT::MAX` (32768, 65535) is `SQL_ERROR`/`07009` with no APD/IPD record growth and an unchanged earlier binding and `SQL_DESC_COUNT`; 32767 is accepted; no sidecar frame is sent. |
| `num_params_reports_the_marker_count_after_prepare` | mock sidecar | `HY010` before prepare; the prepared text's marker count afterwards; bindings and `SQL_RESET_PARAMS` do not change the count; a marker inside a string literal is not counted; a null output pointer is guarded. |
| `describe_param_reports_the_sidecar_parameter_metadata` | mock sidecar | `HY010` before prepare; the mock's per-marker records (VARCHAR, ColumnSize `10 * n`, digits 0, `SQL_NULLABLE`) for parameters 1 and 2; `07009` for 0 and for a number past the markers; a binding does not change the answer; a statement with no markers reports no parameters. |
| `describe_param_ignores_markers_inside_string_literals` | mock sidecar | A quoted `?` is a literal, not a marker: `select '?' ... where id = ?` has one parameter, so parameter 2 is `07009`. |
| `describe_param_rejects_malformed_sidecar_metadata` | mock sidecar | A successful reply whose SQL type is not a valid ODBC type is `HY000`. |
| `describe_param_reports_a_transport_failure` | mock sidecar | A sidecar that exits after prepare makes `SQLDescribeParam` `08S01` and leaves the process exited. |
| `bind_parameter_accepts_output_and_input_output_kinds_host_locally` | host-local | `SQL_PARAM_OUTPUT` and `SQL_PARAM_INPUT_OUTPUT` bind; an OUTPUT bind with both pointers null succeeds and discards; a null value with an ordinary indicator and INPUT_OUTPUT with both null stay `HY009`; a null indicator with a non-null value is accepted for INPUT and INPUT_OUTPUT; no frame is sent. |
| `describe_param_after_exec_direct_reports_the_sidecar_metadata` | mock sidecar | After a successful `SQLExecDirect` of a two-marker statement, parameters 1 and 2 report the mock's records (VARCHAR, ColumnSize `10 * n`, digits 0, `SQL_NULLABLE`); a number past the markers is `07009`. |
| `describe_param_after_a_closed_direct_execute_cursor_is_hy010` | mock sidecar | Describing succeeds while a directly executed cursor is open; `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` return the statement to idle, so a later `SQLDescribeParam` is `HY010`. |
| `describe_param_after_a_failed_exec_direct_is_hy010` | mock sidecar | A failed `SQLExecDirect` (the mock's `FAIL` marker) discards the execution state, so `SQLDescribeParam` is `HY010`. |

The execution half is in
`test-harness/tests/statement_parameter_execution.rs` against the mock's
`select name from customers where customer_id = ?` shape (the substituted
literal selects the row):

| Scenario | Portability | What it proves |
|---|---|---|
| `exec_direct_sends_a_text_binding_converted_to_the_sql_type` | mock sidecar | `SQL_C_CHAR` `"3"` bound as `SQL_INTEGER` is converted, sent, and substituted; the row is `Carol`. |
| `execute_sends_the_current_apd_snapshot_each_time` | mock sidecar | A prepared statement executes with `1` (`Alice`), then a rebind to `2` is sent by the next `SQLExecute` (`Bob`). |
| `a_null_parameter_is_sent_as_a_null_cell` | mock sidecar | A NULL binding arrives as a NULL cell; the substituted `= NULL` matches no row (empty page, row count 0). |
| `execute_rejects_deferred_and_unconvertible_parameter_values` | mock sidecar / host-local | Data-at-execution enters `SQL_NEED_DATA` with no frame sent, then the assembled chunk executes on the final `SQLParamData`; `SQL_C_DOUBLE` to `SQL_INTEGER` truncates to a whole number and succeeds; non-numeric text is `22018`; text losing whole digits is `22001`; `SQL_C_WCHAR` converts like `SQL_C_CHAR`. The SDK unit tests also pin the `ColumnSize` truncation `22001`, the fractional `22001`, and `SQL_DEFAULT_PARAM` `07S01`. |
| `the_mock_rejects_a_marker_count_mismatch` | mock sidecar | One binding for two markers, and no bindings after `SQL_RESET_PARAMS`, are now the host-local `07002` (no request reaches the mock); the mock's own `07002` remains reachable only for the ordering/greater-than cases. |
| `exec_direct_writes_back_a_character_output_parameter` | mock sidecar | A character `SQL_PARAM_OUTPUT` binding receives `output-1` and the indicator is its untruncated byte length (8). |
| `output_parameter_null_writes_sql_null_data_and_leaves_the_buffer_untouched` | mock sidecar | The `OUTPUT_NULL` convention returns a NULL cell: the indicator is `SQL_NULL_DATA` and the data buffer keeps its sentinel. |
| `output_parameter_null_with_a_null_indicator_is_22002` | mock sidecar | An `SQL_PARAM_OUTPUT` binding with a non-null value buffer and a null `StrLen_or_IndPtr` receives a NULL cell (`OUTPUT_NULL`): `SQL_ERROR`/`22002`, buffer untouched. |
| `input_output_parameter_null_with_a_null_indicator_is_22002` | mock sidecar | The same for `SQL_PARAM_INPUT_OUTPUT` after input substitution: `SQL_ERROR`/`22002`, buffer untouched. |
| `output_parameter_absent_record_with_a_null_indicator_is_22002` | mock sidecar | An `SQL_PARAM_OUTPUT` binding whose record the sidecar omits (an unmodeled SQL type) with a null `StrLen_or_IndPtr`: `SQL_ERROR`/`22002`, buffer untouched. |
| `output_parameter_value_with_a_null_indicator_writes_the_value` | mock sidecar | A non-NULL returned value with a null `StrLen_or_IndPtr` still writes `output-1` and succeeds (green now and after; the guard against an over-broad `22002`). |
| `output_character_truncation_is_01004_with_the_untruncated_indicator` | mock sidecar | A four-byte character buffer truncates `output-1` to three characters plus NUL, warns `01004`, and reports 8 in the indicator. |
| `output_parameter_conversion_failure_reports_the_conversion_sqlstate` | mock sidecar | The write-back gate defers to `to_c::convert`: an output binding whose C/SQL pair is undefined is `07006` (for example `SQL_C_GUID` bound to a non-GUID SQL type), a defined-but-deferred pair (exact numeric to a single-field interval C target) is `HYC00`, and the pre-gate supported targets `SQL_C_BINARY`, `SQL_C_NUMERIC`, `SQL_C_GUID` (on `SQL_GUID`), interval C, and `SQL_C_DEFAULT` convert per the SQL-to-C matrix instead of failing the gate. |
| `input_output_parameter_writes_back_after_input_substitution` | mock sidecar | An `SQL_PARAM_INPUT_OUTPUT` integer supplied 3 selects `Carol` and then receives the output 41 in the same buffer. |
| `repeated_execute_rewrites_the_output_parameter` | mock sidecar | A second `SQLExecute` overwrites a cleared output buffer with the same value. |
| `a_failed_reply_writes_no_output_parameter` | mock sidecar | A failed `SQLExecute` leaves the output buffer and indicator untouched. |
| `a_sidecar_without_output_parameter_support_is_hyc00_at_execute` | mock sidecar | A sidecar that omits `HelloResponse.supports_output_parameters` makes the execute `HYC00` with no execute frame. |
| `an_output_parameter_with_both_pointers_null_discards_the_value` | mock sidecar | An OUTPUT bind with both pointers null executes and discards the returned value (no buffer). |

The character-to-exact-numeric and character-to-timestamp input conversions are
in `test-harness/tests/statement_parameter_conversions.rs`. These are direct
SDK conformance tests, not captured SQL Server scenarios. Each success case
runs against the mock so a converted value (or a leaked pre-conversion failure)
is observable; each error case checks that no frame reached the mock.

| Scenario | Portability | What it proves |
|---|---|---|
| `bind_parameter_character_decimal_text_converts_at_the_bound_precision_and_scale` | mock sidecar / host-local | `SQL_DECIMAL(6,2)` `"1234.56"` and `SQL_NUMERIC(6,2)` `"-1234.56"` convert and reach the mock; `"3"` at scale 2 pads; the approximate-numeric-literal `"1.5E2"` converts to `150.0` at `DECIMAL(4,1)`; `SQL_DECIMAL(1,0)` `"3"` selects `Carol`. |
| `bind_parameter_character_decimal_text_ignores_blanks_and_accepts_signs_and_the_decimal_point` | mock sidecar / host-local | `" 3 "` and `"+3"` select `Carol` (blanks and sign); `"-3"` converts to a negative literal; the grammar's `.5`, `5.`, and `+3.5` all convert. |
| `bind_parameter_character_decimal_text_with_fractional_digits_beyond_the_scale_is_22001` | host-local | `"1234.56"` at scale 1 and `"3.56"` at scale 1 lose fractional digits: `22001`, no frame. |
| `bind_parameter_character_decimal_text_losing_whole_digits_is_22001` | host-local | `"12345"` at precision 4 loses whole digits: `22001`, no frame (the function-specific character table's truncation state). |
| `bind_parameter_character_decimal_text_outside_the_representable_range_is_22003` | host-local | A 39-digit value is outside the representable numeric domain: `22003`, no frame. |
| `bind_parameter_character_decimal_text_that_is_not_a_numeric_literal_is_22018` | host-local | Letters, a trailing character, a second period, a missing exponent (`"1e"`), an empty string, and blanks are `22018`, no frame. |
| `bind_parameter_character_timestamp_text_accepts_the_reference_literal_formats` | mock sidecar / host-local | Timestamp text (with and without fractional seconds), a date literal, a time literal, surrounding blanks, and the `SQL_TIMESTAMP` identifier convert through `SQLExecDirect` and `SQLExecute`. |
| `bind_parameter_character_timestamp_fractional_seconds_beyond_the_precision_is_22008` | host-local | Six fractional digits at precision 3 and one digit at precision 0 are `22008`, no frame. |
| `bind_parameter_character_timestamp_text_with_an_invalid_format_or_calendar_is_22018` | host-local | Wrong separators, `T`, an impossible day/month/hour/minute, and a malformed prepared value are `22018`, no frame. |
| `bind_parameter_wide_character_decimal_and_timestamp_text_converts_like_sql_c_char` | mock sidecar / host-local | `SQL_C_WCHAR` decimal and timestamp values convert and reach the mock; the wide `22001` and `22018` states match `SQL_C_CHAR`. |

The datetime descriptor-reporting tests are in the new
`test-harness/tests/statement_descriptor.rs` (the file did not exist before this
slice). They are direct SDK conformance tests, not captured SQL Server
scenarios; each reads the implicit APD, ARD, or IPD host-locally through both
the ANSI and wide entrypoints.

| Scenario | Portability | What it proves |
|---|---|---|
| `bind_parameter_apd_reports_datetime_descriptor_fields` | host-local | For `SQL_C_TYPE_DATE`/`TIME`/`TIMESTAMP` (91/92/93) and `SQL_C_DATE`/`TIME`/`TIMESTAMP` (9/10/11), the APD record 1 reports `SQL_DESC_TYPE` = `SQL_DATETIME` (9), `SQL_DESC_CONCISE_TYPE` = the concise C type, `SQL_DESC_DATETIME_INTERVAL_CODE` = 1/2/3, and `SQL_DESC_OCTET_LENGTH` = 6/6/16 through `SQLGetDescField`/`SQLGetDescFieldW`, and `TypePtr` = 9, `SubTypePtr` = 1/2/3, `LengthPtr` = 6/6/16 through `SQLGetDescRec`/`SQLGetDescRecW`. |
| `bind_col_ard_reports_datetime_descriptor_fields` | host-local | For the same two identifier families as `SQLBindCol` `TargetType`, the ARD record 1 reports the same `SQL_DESC_TYPE`/`SQL_DESC_CONCISE_TYPE`/`SQL_DESC_DATETIME_INTERVAL_CODE`/`SQL_DESC_OCTET_LENGTH` fields and `SQLGetDescRec`/`W` `TypePtr`/`SubTypePtr`/`LengthPtr` values. |
| `bind_parameter_ipd_reports_datetime_descriptor_fields` | host-local | For `SQL_TYPE_DATE`/`TIME`/`TIMESTAMP` (91/92/93) and `SQL_DATE`/`TIME`/`TIMESTAMP` (9/10/11) as `ParameterType`, the IPD record 1 reports `SQL_DESC_TYPE` = 9, `SQL_DESC_CONCISE_TYPE` = the concise SQL type, `SQL_DESC_DATETIME_INTERVAL_CODE` = 1/2/3, and `SQLGetDescRec`/`W` `TypePtr` = 9, `SubTypePtr` = 1/2/3. |

### Parameter-array scenarios (ADR 0029)

These are direct SDK conformance tests against the mock, not captured SQL
Server scenarios. The new file is
`test-harness/tests/statement_parameter_arrays.rs`; the attribute and
array-size tests update `test-harness/tests/statement_attributes.rs`;
`test-harness/tests/statement_parameter_execution.rs` needs no change (the
array execution tests live in the new file). Each test's `SidecarConfig` runs
the mock so a stray frame would be observable.

`test-harness/tests/statement_parameter_arrays.rs`:

| Scenario | Portability | What it proves |
|---|---|---|
| `parameter_array_executes_with_the_capability` | mock sidecar | `SQL_ATTR_PARAMSET_SIZE` 3 with `select name from customers where customer_id = ?` and values `[1,2,3]` executes; the request carries `values` (not `value`); the first set returns `Alice`; `parameter_rows` has three success records. |
| `parameter_array_without_the_capability_is_hyc00_at_execute` | mock sidecar | With `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS`, a descriptor-set `SQL_DESC_ARRAY_SIZE` 2 with a bound parameter is `SQL_ERROR`/`HYC00` at `SQLExecDirect`/`SQLExecute` before any request; the mock report file is unchanged. |
| `parameter_array_with_no_bound_parameter_is_ignored` | mock sidecar | `SQL_ATTR_PARAMSET_SIZE` 10 with no bound parameter executes a marker-free statement with `SQL_SUCCESS`; no `values` is sent. |
| `parameter_array_operation_ignore_skips_the_set` | mock sidecar | Operation array `[SQL_PARAM_PROCEED, SQL_PARAM_IGNORE, SQL_PARAM_PROCEED]` sends only sets 1 and 3; set 2 gets `SQL_PARAM_UNUSED`; the reply's dense `parameter_rows` map back to original set numbers 1 and 3. |
| `parameter_array_operation_row_status_ignore_values_skip_the_set` | mock sidecar | Operation array entries `SQL_ROW_DELETED` (1), `SQL_ROW_UPDATED` (2), and `SQL_ROW_ERROR` (5) skip the set and write `SQL_PARAM_UNUSED`. |
| `parameter_array_operation_row_status_proceed_values_execute_the_set` | mock sidecar | Operation array entries `SQL_ROW_SUCCESS` (0), `SQL_ROW_SUCCESS_WITH_INFO` (6), and `SQL_ROW_ADDED` (4) execute the set. |
| `parameter_array_operation_norow_and_unrecognized_values_proceed` | mock sidecar | Operation array entries `SQL_ROW_NOROW` (3) and an unrecognized value (for example 99) proceed, matching the null-pointer default. |
| `parameter_array_all_sets_ignored_sends_no_request` | mock sidecar | Every set `SQL_PARAM_IGNORE`: no request, `SQL_SUCCESS`, processed count 0, every status `SQL_PARAM_UNUSED`. |
| `parameter_array_status_array_reports_success_and_processed_count` | mock sidecar | Three successful sets: status array `[SQL_PARAM_SUCCESS, SQL_PARAM_SUCCESS, SQL_PARAM_SUCCESS]`, processed count 3. |
| `parameter_array_status_array_reports_success_with_info` | mock sidecar | A `WARN` set: status `SQL_PARAM_SUCCESS_WITH_INFO`, top-level `SQL_SUCCESS_WITH_INFO`/`01S02`, processed count includes the set. |
| `parameter_array_status_array_reports_error_and_unused` | mock sidecar | A `FAIL` set at set 2 of 4: status array `[SQL_PARAM_SUCCESS, SQL_PARAM_ERROR, SQL_PARAM_UNUSED, SQL_PARAM_UNUSED]`, processed count 2, top-level `SQL_ERROR`. |
| `parameter_array_processed_count_is_zero_on_no_data` | mock sidecar | A zero-row DML array (`update customers set name = name where customer_id = ?` with `[99]`): `SQL_NO_DATA`, processed count 0. |
| `parameter_array_processed_count_is_the_error_set_on_a_partial_array` | mock sidecar | `FAIL` at set 2 of 4: processed count 2 (the error set's original set number), statuses for the reported sets, `SQL_PARAM_UNUSED` for the rest. |
| `parameter_array_processed_count_is_zero_on_a_pre_execution_error` | mock sidecar | A `07002` marker-count mismatch and an `HY000` malformed reply: processed count 0, no status entries. |
| `parameter_array_processed_count_is_the_failing_set_on_a_conversion_error` | host-local | Set 2 of 3 has non-numeric text for `SQL_INTEGER`: `SQL_ERROR`/`22018`, `SQL_DIAG_ROW_NUMBER` = 2, no request, processed count 2, status array not written. |
| `parameter_array_null_processed_pointer_writes_nothing` | mock sidecar | A null `SQL_ATTR_PARAMS_PROCESSED_PTR` succeeds and writes nothing. |
| `parameter_array_null_status_pointer_writes_nothing` | mock sidecar | A null `SQL_ATTR_PARAM_STATUS_PTR` succeeds and writes nothing. |
| `parameter_array_conversion_error_in_a_set_reports_the_original_set_number` | host-local | Set 1 ignored, set 2 fails conversion: `SQL_DIAG_ROW_NUMBER` = 2 (the original set number, not the wire index 1), processed count 2, no request, status array not written. |
| `parameter_array_marker_count_mismatch_is_07002_per_parameter_number` | mock sidecar | One parameter with three values for two markers: `SQL_ERROR`/`07002`, no `parameter_rows`, processed count 0, no status entries. |
| `parameter_array_malformed_request_is_hy000` | mock sidecar (direct wire) | Both `value` and `values`; `values` without the capability; ragged lengths; `values` on an output-only parameter; empty `values`: `HY000` before any set executes, no status entries, processed count 0. |
| `parameter_array_oversize_request_is_rejected_before_enqueue` | host-local | A large array exceeding the parameter budget is `HY090` before materializing the full list; the final encoded-length check is `HY000`; no request. |
| `parameter_array_malformed_reply_is_hy000` | mock sidecar | `MOCK_SIDECAR_PARAMETER_ARRAY_MALFORMED_REPLY` selects `non-array`, `row-zero`, `row-out-of-range`, `row-duplicate`, `status-invalid`, `list-too-long`, and `short-success`: each is `HY000` with the statement state unchanged. |
| `parameter_array_reply_size_partial_array_is_hy000_with_reported_statuses` | mock sidecar | `MOCK_SIDECAR_PARAMETER_ARRAY_REPLY_LIMIT=2` on four sets: top-level `HY000`, statuses for sets 1–2, `SQL_PARAM_UNUSED` for sets 3–4, processed count 2. |
| `parameter_array_partial_array_reports_the_error_set_and_unused_sets` | mock sidecar | `FAIL` at set 2 of 4: top-level `SQL_ERROR`, statuses `[SUCCESS, ERROR, UNUSED, UNUSED]`, processed count 2, `SQL_DIAG_ROW_NUMBER` = 2. |
| `parameter_array_continue_after_error_reports_success_with_info` | mock sidecar | `FAIL_CONTINUE` at set 2 of 3: `SQL_SUCCESS_WITH_INFO`, statuses `[SUCCESS, ERROR, SUCCESS]`, processed count 3, per-row diagnostics for set 2. |
| `parameter_array_per_row_diagnostics_report_the_original_set_number` | mock sidecar | `FAIL` at set 2: `SQL_DIAG_ROW_NUMBER` = 2, `SQL_DIAG_COLUMN_NUMBER` = the parameter number or `SQL_COLUMN_NUMBER_UNKNOWN`; `SQL_NO_ROW_NUMBER`/`SQL_NO_COLUMN_NUMBER` for unassociated records. |
| `parameter_array_diagnostics_cap_at_sixteen_records` | mock sidecar | A set with more than 16 diagnostics: the host retains 16 records (evicting the oldest); the mock caps each `ParameterRowResult.diagnostics` at 16. |
| `parameter_array_select_returns_one_result_set_per_set` | mock sidecar | `select name from customers where customer_id = ?` with `[1,2,3]`: `SQLMoreResults` steps `Alice`, `Bob`, `Carol`, then `SQL_NO_DATA`; `SQLRowCount` is -1 per set. |
| `parameter_array_dml_returns_one_row_count_per_set` | mock sidecar | `update customers set name = name where customer_id = ?` with `[1,2,3]`: `SQLRowCount` 1, 1, 1 through `SQLMoreResults`; with `[1,2,99]` the third `SQLRowCount` is `SQL_NO_DATA`. |
| `parameter_array_more_results_error_item_reports_the_set_and_continues` | mock sidecar | `FAIL_CONTINUE` at set 2: `SQLMoreResults` returns `SQL_ERROR` with `SQL_DIAG_ROW_NUMBER` = 2; a subsequent `SQLMoreResults` continues to set 3. |
| `parameter_array_more_results_steps_through_sets_and_ends_with_no_data` | mock sidecar | `SQLMoreResults` returns `SQL_SUCCESS` per set and `SQL_NO_DATA` at the end; `SQLCloseCursor` discards the remaining sets. |
| `parameter_array_output_parameters_write_back_per_set` | mock sidecar | `{call usp_parameter_echo(?, ?)}` with input `[3,5]` and output-only parameter 2: set 1 buffer 4, set 2 buffer 6; row-wise and column-wise plus offset addressing. |
| `parameter_array_output_parameter_null_and_absent_sets_set_sql_null_data` | mock sidecar | `OUTPUT_NULL` sets each set's indicator `SQL_NULL_DATA`; an absent record sets `SQL_NULL_DATA`. |
| `parameter_array_output_parameter_requires_the_output_capability_per_set` | mock sidecar | Withheld `supports_output_parameters`: `HYC00` before any request; with the capability: per-set write-back. |
| `parameter_array_data_at_execution_reports_the_row_needing_data` | mock sidecar | Set 2 has `SQL_DATA_AT_EXEC`: `SQL_NEED_DATA`, processed pointer 2; `SQLParamData` returns the scalar `ParameterValuePtr` (the array address), not an element; `SQLPutData` supplies the chunk; the final `SQLParamData` executes all sets. |
| `parameter_array_data_at_execution_error_sets_the_processed_row_and_status` | mock sidecar | An error in a data-at-execution set sets the processed pointer to the row, the status to `SQL_PARAM_ERROR`, and returns `SQL_ERROR`. |
| `parameter_array_get_info_reports_batch_mode_with_the_capability` | mock sidecar | `SQLGetInfo(SQL_PARAM_ARRAY_ROW_COUNTS)` = `SQL_PARC_BATCH` (1) and `SQLGetInfo(SQL_PARAM_ARRAY_SELECTS)` = `SQL_PAS_BATCH` (1) with the capability. |
| `parameter_array_get_info_reports_zero_without_the_capability` | mock sidecar | With `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS`, both values are 0; both are connection-scoped (`08003` before connect or after disconnect). |

`test-harness/tests/statement_attributes.rs` (updates):

| Scenario | Portability | What it proves |
|---|---|---|
| `statement_attributes` (revised) | mock sidecar | The six `SQL_ATTR_PARAM*` ids are host-owned (set/get round-trip, no sidecar frame); `SQL_ATTR_ROW_OPERATION_PTR` stays forwarded `HYC00`. |
| `parameter_array_attributes_are_host_owned_and_round_trip` | host-local | Six ids set/get host-locally; `SQL_ATTR_PARAMSET_SIZE` accepts `1..=65535`, rejects 0 and 65536 with `HY024` leaving the stored value unchanged; `SQL_ATTR_PARAM_BIND_TYPE` accepts 0 and a non-negative row size, rejects a negative value with `HY024`; pointer attributes store addresses including null; `SQLGetStmtAttr` widths (`SQLULEN`, `SQLULEN *`, `SQLUSMALLINT *`); a null output pointer writes nothing and succeeds. |
| `parameter_array_attributes_keep_descriptor_field_behavior` | host-local | `SQLSetDescField`/`SQLGetDescField` on the APD/IPD headers unchanged: `SQL_DESC_ARRAY_SIZE` on the IPD is `HY091`; `SQL_DESC_BIND_TYPE`/`SQL_DESC_BIND_OFFSET_PTR` are application-descriptor only; `SQL_DESC_ARRAY_SIZE` allows 0 and caps at 65,535; the statement attribute and descriptor header share the store; `rows_processed_width` is `SQLULEN` via `SQL_ATTR_PARAMS_PROCESSED_PTR` and `SQLUINTEGER` via `SQLSetDescField(SQL_DESC_ROWS_PROCESSED_PTR)` on the IPD; the IRD `SQL_DESC_ROWS_PROCESSED_PTR` stays `SQLULEN *`. |
| `parameter_array_set_size_with_no_bound_parameter_succeeds_host_side` | mock sidecar | `SQLSetStmtAttr(SQL_ATTR_PARAMSET_SIZE, 10)` with no bound parameter succeeds host-side with no sidecar frame (fixing the forwarded-policy gap); execute with no bound parameter succeeds. |
| `parameter_array_set_size_requires_the_capability_at_set_time` | mock sidecar | With `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS`, `SQLSetStmtAttr(SQL_ATTR_PARAMSET_SIZE, 2)` is `SQL_ERROR`/`HYC00` and leaves the stored value unchanged; value 1 succeeds; with the capability value 2 succeeds. |
| `parameter_array_attributes_are_not_forwarded_to_the_sidecar` | mock sidecar | Set/get of the six ids sends no `set_attribute`/`get_attribute` frame (mock report file unchanged). |
| `apd_array_size_above_one_executes_with_the_capability` | mock sidecar | Descriptor-set `SQL_DESC_ARRAY_SIZE` 2 with a bound parameter executes against the mock (the capability is advertised); the request carries `values`. |
| `apd_array_size_above_one_is_rejected_without_the_capability` (revised from `apd_array_size_above_one_is_rejected_before_any_request`) | mock sidecar | With `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS`, descriptor-set `SQL_DESC_ARRAY_SIZE` 2 with a bound parameter is `SQL_ERROR`/`HYC00` before any request; the mock report file is unchanged. |
| `apd_array_size_is_ignored_with_no_bound_parameter` (existing) | mock sidecar | Descriptor-set `SQL_DESC_ARRAY_SIZE` 10 with no bound parameter executes with `SQL_SUCCESS`. |

Mock unit tests (`test-harness/src/bin/mock_sidecar/mod.rs`):

| Scenario | Portability | What it proves |
|---|---|---|
| `parameter_array_substitution_executes_each_set` | mock unit | Per-set substitution and execution; `parameter_rows` dense in set order. |
| `parameter_array_rejects_malformed_requests_with_hy000` | mock unit | Both `value` and `values`; `values` without the capability; ragged lengths; `values` on an output-only parameter; empty `values`: `HY000` before any set executes. |
| `parameter_array_rejects_a_marker_count_mismatch_with_07002` | mock unit | The count is per parameter number, not per set; no `parameter_rows`. |
| `parameter_array_output_parameters_are_per_set` | mock unit | The echo procedure returns per-set output parameter 2 (4, 6). |
| `parameter_array_batch_queue_holds_one_item_per_set` | mock unit | One queued item per set after the first; the queue is capped at 65,535 sets; a larger request is `HY000`. |
| `parameter_array_reply_size_bound_returns_a_partial_array` | mock unit | 16 diagnostics per row; stop before the set whose record would exceed `MAX_MESSAGE_SIZE`; top-level `HY000` partial array. |
| `parameter_array_withhold_switch_withholds_the_response_bit` | mock unit | `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS` withholds `HelloResponse.supports_parameter_arrays`. |
| `parameter_array_forwarded_attribute_group_stays_hyc00` | mock unit | Direct-wire `set_attribute`/`get_attribute` for the six ids returns `HYC00` (old host behavior). |

Java tests (`samples/java-sample/`):

| Scenario | Portability | What it proves |
|---|---|---|
| `ParameterSubstitutionTest.parameterArraySubstitutesEachSet` | Java unit | Per-set substitution and execution; `parameter_rows` dense in set order. |
| `ParameterSubstitutionTest.parameterArrayRejectsMalformedRequestsWithHy000` | Java unit | Both `value` and `values`; `values` without the capability; ragged lengths; `values` on an output-only parameter; empty `values`: `HY000`. |
| `ParameterSubstitutionTest.parameterArrayCountMismatchIs07002` | Java unit | The count is per parameter number, not per set. |
| `ParameterSubstitutionTest.parameterArrayOutputParametersArePerSet` | Java unit | The echo procedure returns per-set output parameter 2 (4, 6). |
| `AttributePolicyTest.statementAttributePolicyMatchesTheReferenceTable` (extended) | Java unit | The six ids stay in the forwarded `HYC00` group. |
| `WireBackendParityTest.parameterArrayCapabilityAndRows` | Java unit | `HelloResponse.supports_parameter_arrays = 22`; `Parameter.values` handled; `parameter_rows` returned. |
| `ResponseFactoryTest.helloAdvertisesParameterArrays` | Java unit | The `HelloResponse` literal advertises `supports_parameter_arrays = 22`. |

### Captured SQL Server scenarios (fixture commit)

Appended to `Scenarios.Bind` in this order. Every row was captured against SQL
Server 2022 through `SQLSRV32`; the outcome is the captured return and, where
the scenario matched it, SQLSTATE.

| Scenario | Replay / portability | Captured (SQLSRV32) | Classification |
|---|---|---|---|
| `bind_parameter_input_integer` | flex / portable | `SQL_SUCCESS` (SQL_C_SLONG / SQL_INTEGER, ColumnSize 10) | golden |
| `bind_parameter_input_character` | flex / portable | `SQL_SUCCESS` (SQL_C_CHAR / SQL_VARCHAR, ColumnSize 20) | golden |
| `bind_parameter_rebind_same_number` | flex / portable | `SQL_SUCCESS` twice on parameter 1 | golden |
| `bind_parameter_parameter_number_grows_count` | flex / portable | `SQL_SUCCESS` for parameters 3 then 1 | golden |
| `bind_parameter_deferred_c_types` | flex / portable | `SQL_SUCCESS` for C_DEFAULT/VARCHAR, C_BINARY/VARBINARY, C_NUMERIC/NUMERIC | golden |
| `bind_parameter_unknown_sql_type` | flex / portable | `SQL_ERROR` / `HY004` (driver) | golden |
| `bind_parameter_null_value_null_data` | flex / portable | `SQL_SUCCESS` (null value, indicator `SQL_NULL_DATA`) | golden |
| `bind_parameter_null_value_data_at_exec` | flex / portable | `SQL_SUCCESS` (null value, indicator `SQL_DATA_AT_EXEC`) | golden |
| `bind_parameter_negative_decimal_digits_numeric` | flex / portable | `SQL_ERROR` / `HY104` (driver, invalid scale) | golden |
| `bind_parameter_column_size_out_of_range_character` | flex / portable | `SQL_ERROR` / `HY104` (driver, invalid precision) | golden |
| `bind_parameter_output_kind` | flex / portable | `SQL_SUCCESS` (`SQL_PARAM_OUTPUT`) | golden |
| `bind_parameter_input_output_kind` | flex / portable | `SQL_SUCCESS` (`SQL_PARAM_INPUT_OUTPUT`) | golden |
| `bind_parameter_streamed_output_kinds` | flex / portable | `SQL_ERROR` / `HY105` (DM) for both streamed kinds; the host binds (`SQL_SUCCESS`) and implements the full streaming slice | `PENDING_REPLAY` |
| `bind_parameter_null_indicator` | flex / portable | `SQL_SUCCESS` (null `StrLen_or_IndPtr`, non-null value) | golden |
| `bind_parameter_null_value_ordinary_indicator` | flex / portable | `SQL_SUCCESS` (null value, indicator 9) | `PENDING_REPLAY` |
| `bind_parameter_negative_decimal_digits_ignored` | flex / portable | `SQL_SUCCESS` (SQL_INTEGER, DecimalDigits -1) | golden |
| `bind_parameter_column_size_ignored_for_integer` | flex / portable | `SQL_SUCCESS` (SQL_INTEGER, ColumnSize `SQLULEN` max) | golden |
| `bind_parameter_parameter_number_zero` | flex / dm | `SQL_ERROR` / `07009` (DM) | not replayed |
| `bind_parameter_invalid_kind` | flex / dm | `SQL_ERROR` / `HY105` (DM) | not replayed |
| `bind_parameter_unknown_value_type` | flex / dm | `SQL_ERROR` / `HY003` (DM) | not replayed |
| `bind_parameter_negative_buffer_length` | flex / dm | `SQL_ERROR` / `HY090` (DM) | not replayed |
| `bind_parameter_null_value_and_indicator` | flex / dm | `SQL_ERROR` / `HY009` (DM) | not replayed |
| `bind_parameter_execute_character_integer` | flex / portable | `SQL_SUCCESS`; `SQL_C_CHAR` `"3"` bound as `SQL_INTEGER` executes and fetches `Carol` (indicator 5) | golden |
| `bind_parameter_execute_character_varchar` | flex / portable | `SQL_SUCCESS`; `SQL_C_CHAR` `"Alice"` bound as `SQL_VARCHAR(5)` executes and fetches `Alice` (indicator 5) | golden |
| `bind_parameter_execute_integer` | flex / portable | `SQL_SUCCESS`; `SQL_C_SLONG` 3 bound as `SQL_INTEGER` executes and fetches `Carol` (indicator 5) | golden |
| `bind_parameter_execute_double` | flex / portable | `SQL_SUCCESS`; `SQL_C_DOUBLE` 3.0 bound as `SQL_DOUBLE` executes and fetches `Carol` | golden |
| `bind_parameter_execute_double_to_decimal` | flex / portable | `SQL_SUCCESS`; `SQL_C_DOUBLE` 3.4 bound as `SQL_DECIMAL(10,0)` truncates to 3 and fetches `Carol` | golden |
| `bind_parameter_execute_float` | flex / portable | `SQL_SUCCESS`; `SQL_C_FLOAT` 3.0 bound as `SQL_REAL` executes and fetches `Carol` | golden |
| `bind_parameter_execute_timestamp` | flex / portable | `SQL_SUCCESS`; `SQL_C_TYPE_TIMESTAMP` 2023-01-15 10:30:00 bound as `SQL_TYPE_TIMESTAMP` executes and fetches `Alice` | golden |
| `bind_parameter_execute_date` | flex / portable | `SQL_ERROR` / `HYC00` at bind for `SQL_C_TYPE_DATE` → `SQL_TYPE_DATE` (SQLSRV32 limitation); the capture stops there | `PENDING_REPLAY` (documented capture limitation) |
| `bind_parameter_execute_time` | flex / portable | `SQL_ERROR` / `HYC00` at bind for `SQL_C_TYPE_TIME` → `SQL_TYPE_TIME` (SQLSRV32 limitation); the capture stops there | `PENDING_REPLAY` (documented capture limitation) |
| `bind_parameter_execute_date_to_timestamp` | flex / portable | `SQL_SUCCESS`; `SQL_C_TYPE_DATE` 2023-01-15 bound as `SQL_TYPE_TIMESTAMP` executes and fetches `Alice` | golden |
| `bind_parameter_execute_null` | flex / portable | `SQL_SUCCESS`; a NULL `SQL_INTEGER` binding executes, `customer_id = NULL` matches no row, fetch `SQL_NO_DATA` | golden |
| `bind_parameter_execute_input_output_value` | flex / portable | `SQL_SUCCESS`; `SQL_PARAM_INPUT_OUTPUT` parameter 2 against `usp_parameter_echo` returns 4 (`04000000`, indicator 4) | golden |
| `bind_parameter_execute_output_value` | flex / portable | `SQL_SUCCESS`; `SQL_PARAM_OUTPUT` parameter 2 against `usp_parameter_echo` returns 4 (`04000000`, indicator 4) | golden |

The `connect` setup step in every scenario returns `SQL_SUCCESS_WITH_INFO` with
the SQL Server `01000` informational records; it is `role: "setup"` and matched
only on `return`.

## Expected outcomes

| Call | Return | SQLSTATE | State |
|---|---|---|---|
| `SQLBindParameter(stmt, 0, ...)` | `SQL_ERROR` | `07009` | any (checked before prepare) |
| `SQLBindParameter(stmt, 32768, ...)` (or 65535) | `SQL_ERROR` | `07009` | any (host cap, checked with the number gate before any record growth) |
| `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT, 9999, ...)` | `SQL_ERROR` | `HY003` | any (the DM screens it in the capture) |
| `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT, SQL_C_CHAR, 9999, ...)` | `SQL_ERROR` | `HY004` | any |
| `SQLBindParameter(stmt, 1, ..., BufferLength = -1)` | `SQL_ERROR` | `HY090` | any |
| `SQLBindParameter(stmt, 1, 99, ...)` | `SQL_ERROR` | `HY105` | any |
| `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT, SQL_C_DEFAULT` / `SQL_C_BINARY` / `SQL_C_NUMERIC`, `SQL_VARCHAR` / `SQL_VARBINARY` / `SQL_NUMERIC`, ...)` | `SQL_SUCCESS` | — | all bind; `SQL_C_DEFAULT` resolves to the bound SQL type's default C type and converts (D8); `SQL_C_BINARY` converts; `SQL_C_NUMERIC` input converts at execute (D11) |
| `SQLBindParameter(stmt, 3, ...)` then parameter 1, or binding parameter 1 twice | `SQL_SUCCESS` | — | the APD `SQL_DESC_COUNT` grows to the highest number and a rebind replaces the earlier binding |
| `SQLBindParameter(stmt, 1, SQL_PARAM_OUTPUT` / `SQL_PARAM_INPUT_OUTPUT`, ...)` | `SQL_SUCCESS` | — | output/input-output bind is host-local; the capture's SQLSRV32 agrees |
| `SQLBindParameter(stmt, 1, SQL_PARAM_OUTPUT, ..., ParameterValuePtr = null, StrLen_or_IndPtr = null)` | `SQL_SUCCESS` | — | both null discards the output value |
| `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT_OUTPUT_STREAM` / `SQL_PARAM_OUTPUT_STREAM`, ...)` | `SQL_SUCCESS` | — | host: the reference defines the kinds; `SQL_DESC_PARAMETER_TYPE` reports 8/16 on the IPD and APD (the capture's DM returns `HY105`) |
| `SQLBindParameter(stmt, 1, SQL_PARAM_OUTPUT_STREAM, ..., ParameterValuePtr = null, StrLen_or_IndPtr = null)` | `SQL_SUCCESS` | — | both null discards the output value |
| `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT_OUTPUT_STREAM, ..., ParameterValuePtr = null, StrLen_or_IndPtr = null)` | `SQL_ERROR` | `HY009` | kind 8 is not `SQL_PARAM_OUTPUT` |
| execute with a kind-8 binding whose indicator is an ordinary length, `SQL_NTS`, or null | `SQL_ERROR` | `07007` | an input bound buffer is not allowed for `SQL_PARAM_INPUT_OUTPUT_STREAM`; checked before any frame |
| execute with a kind-8 binding whose indicator is `SQL_NULL_DATA` | execute code (e.g. `SQL_SUCCESS` with result set, `SQL_PARAM_DATA_AVAILABLE` otherwise) | — | NULL input; streamed output follows the streaming contract |
| execute with a kind-8 binding whose indicator is `SQL_DEFAULT_PARAM` | `SQL_ERROR` | `07S01` | default input value is disallowed |
| execute with a kind-8 binding whose indicator is `SQL_DATA_AT_EXEC` or `SQL_LEN_DATA_AT_EXEC(len)` | `SQL_NEED_DATA` | — | DAE input; final `SQLParamData` returns the execute code (including `SQL_PARAM_DATA_AVAILABLE`) |
| execute with a kind-16 binding (any indicator, including both pointers null) | execute code | — | indicator ignored at input; no input value; never `07007` or `SQL_NEED_DATA` |
| execute with only streamed outputs (no result set/warning) | `SQL_PARAM_DATA_AVAILABLE` | — | streaming state machine |
| execute with result set or warning and streamed outputs | `SQL_SUCCESS` / `SQL_SUCCESS_WITH_INFO`, then `SQLMoreResults` | warning SQLSTATE | results first, then `SQL_PARAM_DATA_AVAILABLE` |
| `SQLParamData` during streamed phase | `SQL_PARAM_DATA_AVAILABLE` with token; after last, `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`/`SQL_ERROR` | bound write-back SQLSTATE | ascends parameter order; final call writes deferred bound outputs |
| `SQLGetData` on a streamed parameter | matrix return | `01004`, `01S07`, `22003`, `07006`, `HY003`, `HY090`, `HY009`, `22002`, `HY010`, `07009` | same SQL-to-C matrix as columns |
| `SQLMoreResults` batch exhausted with streamed outputs pending | `SQL_PARAM_DATA_AVAILABLE` | — | instead of `SQL_NO_DATA` |
| bound kind 2/4 output alongside a streamed-kind binding | untouched at execute | — | written only at final streamed `SQLParamData`; not on cancel/close/discard |
| disallowed entrypoint while `SQL_PARAM_DATA_AVAILABLE` outstanding | `SQL_ERROR` | `HY010` | before any request; reference whitelist allowed |
| `SQLGetInfo(SQL_GETDATA_EXTENSIONS)` | `SQL_SUCCESS`, value 23 | — | includes `SQL_GD_OUTPUT_PARAMS` (`0x10`) |
| execute with a character `SQL_PARAM_OUTPUT` binding | `SQL_SUCCESS`, buffer `output-1`, indicator 8 | — | write-back through the SQL-to-C matrix |
| execute with a NULL output record | `SQL_SUCCESS`, indicator `SQL_NULL_DATA`, buffer untouched | — | absent/NULL output |
| execute with a short character output buffer | `SQL_SUCCESS_WITH_INFO`, truncated text, indicator = untruncated length | `01004` | right truncation |
| execute with an output C target `SQL_C_BINARY` / `SQL_C_NUMERIC` / `SQL_C_GUID` / interval C / `SQL_C_DEFAULT` | `SQL_SUCCESS` when the SQL-to-C matrix defines the pair | — | the write-back gate defers to `to_c::convert`; `SQL_C_DEFAULT` resolves via the SQL type's default C type |
| execute with an output pair the SQL-to-C matrix does not define | `SQL_ERROR` | `07006` | conversion matches SQLGetData |
| execute with a defined-but-deferred output pair (exact numeric to single-field interval C) | `SQL_ERROR` | `HYC00` | D3 policy decline; conversion matches SQLGetData |
| execute with an output binding against a non-supporting sidecar | `SQL_ERROR` | `HYC00` | checked before any execute frame |
| execute with an output binding whose reply fails | `SQL_ERROR`, buffer and indicator untouched | reply state | no write-back on failure |
| `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT, ..., StrLen_or_IndPtr = null)` | `SQL_SUCCESS` | — | accepted at implementation: the reference assumes a non-NULL value and NUL-terminated character/binary data; the capture's SQLSRV32 binds |
| `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT, ..., ParameterValuePtr = null, *StrLen_or_IndPtr = SQL_NULL_DATA)` | `SQL_SUCCESS` | — | a NULL parameter is bound |
| `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT, ..., ParameterValuePtr = null, *StrLen_or_IndPtr = 9)` | `SQL_ERROR` | `HY009` | host: the reference defines `HY009` only for both null pointers and the capture binds (deviation) |
| `SQLBindParameter(stmt, 1, ..., DecimalDigits = -1, ParameterType = SQL_DECIMAL` / `SQL_NUMERIC` / `SQL_TYPE_TIME` / `SQL_TYPE_TIMESTAMP` / `SQL_TIME` / `SQL_TIMESTAMP` / interval)` | `SQL_ERROR` | `HY104` | the captured SQLSRV32 agrees for SQL_DECIMAL; the 2.x `SQL_TIME`/`SQL_TIMESTAMP` aliases are validated like the 3.x types |
| `SQLBindParameter(stmt, 1, ..., DecimalDigits = -1, ParameterType = SQL_INTEGER)` | `SQL_SUCCESS` | — | ignored for an unmapped type; the capture binds |
| `SQLBindParameter(stmt, 1, ..., ColumnSize` that does not fit `SQLLEN`, `ParameterType = SQL_VARCHAR)` | `SQL_ERROR` | `HY104` | the captured SQLSRV32 agrees (invalid precision) |
| `SQLBindParameter(stmt, 1, ..., ColumnSize` that does not fit `SQLLEN`, `ParameterType = SQL_INTEGER)` | `SQL_SUCCESS` | — | ignored for an unmapped type; the host records a representable APD placeholder; the capture binds |
| `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT, ..., ParameterValuePtr = null, *StrLen_or_IndPtr = SQL_DATA_AT_EXEC)` | `SQL_SUCCESS` | — | a data-at-execution parameter is bound; executing it enters `SQL_NEED_DATA` |
| execute with 1 marker and 1 data-at-execution binding | `SQL_NEED_DATA` | — | the DAE binding counts as bound |
| execute with 2 markers and 1 data-at-execution binding | `SQL_ERROR` | `07002` | host-local before the DAE sequence starts; no request |
| execute with an `SQL_PARAM_OUTPUT` binding on a query with no markers | execute code | — | the `07002` "greater than" clause excludes `SQL_PARAM_OUTPUT`; the output write-back still runs |
| execute with an `SQL_PARAM_OUTPUT` binding aligned to a marker in `{call usp_parameter_echo(?, ?)}` | `SQL_SUCCESS` | — | an output-only binding occupies a marker position |
| `SQLNumParams(stmt)` | `SQL_ERROR` | `HY010` | before a successful prepare |
| `SQLNumParams(stmt)` | `SQL_SUCCESS`, count = the prepared text's marker count | — | prepared |
| `SQLDescribeParam(stmt, 1)` | `SQL_ERROR` | `HY010` | before any prepare or direct execute |
| `SQLDescribeParam(stmt, 0)` | `SQL_ERROR` | `07009` | prepared |
| `SQLDescribeParam(stmt, n)` past the markers | `SQL_ERROR` | `07009` | prepared (sidecar reply) |
| `SQLDescribeParam(stmt, 1)` on `select ... where name = ? and id = ?` | `SQL_SUCCESS`, VARCHAR/10/0/`SQL_NULLABLE` | — | prepared (mock record) |
| `SQLDescribeParam(stmt, 1)` with malformed metadata | `SQL_ERROR` | `HY000` | prepared (mock reply) |
| `SQLDescribeParam(stmt, 1)` after the sidecar exits | `SQL_ERROR` | `08S01` | prepared |
| `SQLDescribeParam(stmt, 1)` after a successful direct execute | `SQL_SUCCESS`, VARCHAR/10/0/`SQL_NULLABLE` | — | directly executed (mock record) |
| `SQLDescribeParam(stmt, 2)` after a successful direct execute | `SQL_SUCCESS`, VARCHAR/20/0/`SQL_NULLABLE` | — | directly executed (mock record) |
| `SQLDescribeParam(stmt, n)` past the markers after a successful direct execute | `SQL_ERROR` | `07009` | directly executed (sidecar reply) |
| `SQLDescribeParam(stmt, 1)` after `SQLCloseCursor`/`SQLFreeStmt(SQL_CLOSE)` of a direct execute | `SQL_ERROR` | `HY010` | direct execution state discarded |
| `SQLDescribeParam(stmt, 1)` after a failed `SQLExecDirect` | `SQL_ERROR` | `HY010` | no successful direct execute |
| `SQLExecDirect`/`SQLExecute` with fewer bindings than markers | `SQL_ERROR` | `07002` | host-local before the round trip; every distinct APD parameter number counts (input, input/output, output-only, DAE); array processed count 0, no status entries; `?` inside a literal or comment is not a marker |
| `SQL_C_CHAR` `"3.5"` bound as `SQL_INTEGER` | `SQL_ERROR` | `22001` | fractional truncation (reference character table) |
| `SQL_C_CHAR` `"9999999999"` bound as `SQL_INTEGER` | `SQL_ERROR` | `22001` | whole-digit truncation (reference character table) |
| `SQL_C_CHAR` `"x"` bound as `SQL_INTEGER` | `SQL_ERROR` | `22018` | not a numeric literal |
| `SQL_C_DOUBLE` `3.5` bound as `SQL_INTEGER` | `SQL_SUCCESS` | — | approximate to exact truncates fractional digits |
| character data longer than the bound `ColumnSize` | `SQL_ERROR` | `22001` | before the round trip |
| `*StrLen_or_IndPtr = SQL_DEFAULT_PARAM` at execute | `SQL_ERROR` | `07S01` | no procedure default |
| data-at-execution at execute | `SQL_NEED_DATA` | — | input in parts; no frame before the value |
| `SQL_C_CHAR` `"1234.56"` / `"-1234.56"` bound as `SQL_DECIMAL(6,2)` / `SQL_NUMERIC(6,2)` | `SQL_SUCCESS` | — | exact conversion at the bound precision and scale |
| `SQL_C_CHAR` `"3"` bound as `SQL_DECIMAL(3,2)` | `SQL_SUCCESS` | — | scale padding to `3.00` |
| `SQL_C_CHAR` `"1.5E2"` bound as `SQL_DECIMAL(4,1)` | `SQL_SUCCESS` | — | an approximate-numeric-literal converts to `150.0` |
| `SQL_C_CHAR` `" 3 "` or `"+3"` bound as `SQL_DECIMAL(1,0)` | `SQL_SUCCESS` | — | leading/trailing blanks and an explicit sign are ignored |
| `SQL_C_CHAR` `"-3"` bound as `SQL_DECIMAL(2,0)` | `SQL_SUCCESS` | — | a negative literal converts |
| `SQL_C_CHAR` `".5"` bound as `SQL_DECIMAL(1,1)` | `SQL_SUCCESS` | — | the grammar's leading period |
| `SQL_C_CHAR` `"5."` bound as `SQL_DECIMAL(1,0)` | `SQL_SUCCESS` | — | the grammar's bare trailing period |
| `SQL_C_CHAR` `"+3.5"` bound as `SQL_DECIMAL(2,1)` | `SQL_SUCCESS` | — | sign and decimal point together |
| `SQL_C_CHAR` `"1234.56"` bound as `SQL_DECIMAL(6,1)` | `SQL_ERROR` | `22001` | fractional-digit truncation, before the round trip |
| `SQL_C_CHAR` `"12345"` bound as `SQL_DECIMAL(4,0)` | `SQL_ERROR` | `22001` | whole-digit truncation (character table), before the round trip |
| `SQL_C_CHAR` 39 digits bound as `SQL_DECIMAL(38,0)` | `SQL_ERROR` | `22003` | outside the representable numeric domain, before the round trip |
| `SQL_C_CHAR` `"abc"`, `"12x"`, `"1.2.3"`, `"1e"`, `""`, or `"   "` bound as `SQL_DECIMAL(5,2)` | `SQL_ERROR` | `22018` | not a numeric literal, before the round trip |
| `SQL_C_CHAR` `"2024-02-29 10:30:00"` bound as `SQL_TYPE_TIMESTAMP` | `SQL_SUCCESS` | — | ODBC-timestamp-literal |
| `SQL_C_CHAR` `"2024-02-29 10:30:00.123456"` at precision 6 | `SQL_SUCCESS` | — | fractional seconds at the bound precision |
| `SQL_C_CHAR` `"2024-02-29 10:30:00.123"` at precision 3 | `SQL_SUCCESS` | — | shorter fraction fits the precision |
| `SQL_C_CHAR` `"2024-02-29"` bound as `SQL_TYPE_TIMESTAMP` | `SQL_SUCCESS` | — | ODBC-date-literal, time set to zero |
| `SQL_C_CHAR` `"10:30:00"` bound as `SQL_TYPE_TIMESTAMP` | `SQL_SUCCESS` | — | ODBC-time-literal, date set to the current date (driver-defined) |
| `SQL_C_CHAR` `" 2024-02-29 10:30:00 "` | `SQL_SUCCESS` | — | leading/trailing blanks are ignored |
| `SQL_C_CHAR` `"2024-02-29 10:30:00"` bound as `SQL_TIMESTAMP` | `SQL_SUCCESS` | — | the ODBC 2.x concise timestamp identifier |
| `SQL_C_CHAR` `"2024-02-29 10:30:00.123456"` at precision 3, or `".1"` at precision 0 | `SQL_ERROR` | `22008` | fractional seconds truncated, before the round trip |
| `SQL_C_CHAR` invalid timestamp text (`"not-a-timestamp"`, `"2024/02/29 10:30:00"`, `"2024-02-29T10:30:00"`) | `SQL_ERROR` | `22018` | not a valid timestamp/date/time literal, before the round trip |
| `SQL_C_CHAR` invalid calendar text (`"2024-02-30 10:30:00"`, `"2024-13-01 00:00:00"`, `"2024-02-29 24:00:00"`, `"2024-02-29 10:60:00"`) | `SQL_ERROR` | `22018` | not a valid literal; the character table has no separate calendar SQLSTATE |
| `SQL_C_WCHAR` `"3"` / `"3.56"` / `"2024-02-29 10:30:00"` / `"2024/02/29 10:30:00"` | as `SQL_C_CHAR` | as `SQL_C_CHAR` | wide parity: success, `22001`, and `22018` |
| `SQLBindParameter` with datetime `ValueType` (91/92/93 or 9/10/11) | `SQL_SUCCESS` | — | APD record 1: `SQL_DESC_TYPE` = `SQL_DATETIME` (9), `SQL_DESC_CONCISE_TYPE` = concise C type, `SQL_DESC_DATETIME_INTERVAL_CODE` = 1/2/3, `SQL_DESC_OCTET_LENGTH` = 6/6/16 |
| `SQLBindParameter` with datetime `ParameterType` (91/92/93 or 9/10/11) | `SQL_SUCCESS` | — | IPD record 1: `SQL_DESC_TYPE` = 9, `SQL_DESC_CONCISE_TYPE` = concise SQL type, `SQL_DESC_DATETIME_INTERVAL_CODE` = 1/2/3 |
| `SQLBindCol` with datetime `TargetType` (91/92/93 or 9/10/11) | `SQL_SUCCESS` | — | ARD record 1: `SQL_DESC_TYPE` = 9, `SQL_DESC_CONCISE_TYPE` = concise C type, `SQL_DESC_DATETIME_INTERVAL_CODE` = 1/2/3, `SQL_DESC_OCTET_LENGTH` = 6/6/16 |
| `SQLGetDescField`/`SQLGetDescFieldW` on APD/ARD/IPD record 1 for a datetime binding | `SQL_SUCCESS` | — | `SQL_DESC_TYPE` = 9, `SQL_DESC_CONCISE_TYPE` = concise type, `SQL_DESC_DATETIME_INTERVAL_CODE` = 1/2/3; `SQL_DESC_OCTET_LENGTH` = 6/6/16 on APD/ARD |
| `SQLGetDescRec`/`SQLGetDescRecW` on APD/ARD/IPD record 1 for a datetime binding | `SQL_SUCCESS` | — | `TypePtr` = 9, `SubTypePtr` = 1/2/3; `LengthPtr` = 6/6/16 on APD/ARD |
| `SQL_C_CHAR` `"3"` bound as `SQL_INTEGER`, execute, fetch, `SQLGetData(SQL_C_CHAR)` | `SQL_SUCCESS`; text `Carol`, indicator 5 | — | bound-value execute lookup (captured) |
| `SQL_C_CHAR` `"Alice"` bound as `SQL_VARCHAR(5)`, execute, fetch | `SQL_SUCCESS`; text `Alice`, indicator 5 | — | character target stays text (captured) |
| `SQL_C_SLONG` 3 bound as `SQL_INTEGER`, execute, fetch | `SQL_SUCCESS`; text `Carol`, indicator 5 | — | integer input (captured) |
| `SQL_C_DOUBLE` 3.0 bound as `SQL_DOUBLE`, execute, fetch | `SQL_SUCCESS`; text `Carol` | — | approximate to approximate (captured) |
| `SQL_C_DOUBLE` 3.4 bound as `SQL_DECIMAL(10,0)`, execute, fetch | `SQL_SUCCESS`; text `Carol` | — | approximate to exact truncates the fraction (captured) |
| `SQL_C_FLOAT` 3.0 bound as `SQL_REAL`, execute, fetch | `SQL_SUCCESS`; text `Carol` | — | float to REAL (captured) |
| `SQL_C_TYPE_TIMESTAMP` 2023-01-15 10:30:00 bound as `SQL_TYPE_TIMESTAMP`, execute, fetch | `SQL_SUCCESS`; text `Alice` | — | timestamp target (captured) |
| `SQL_C_TYPE_DATE` bound as `SQL_TYPE_DATE` / `SQL_C_TYPE_TIME` bound as `SQL_TYPE_TIME` | `SQL_ERROR` | `HYC00` | captured SQLSRV32 driver limitation; the host binds successfully (deviation) |
| `SQL_C_TYPE_DATE` 2023-01-15 bound as `SQL_TYPE_TIMESTAMP`, execute, fetch | `SQL_SUCCESS`; text `Alice` | — | the temporal pair SQLSRV32 supports (captured) |
| `SQL_C_SLONG` NULL (`SQL_NULL_DATA`) bound as `SQL_INTEGER`, execute, fetch | `SQL_SUCCESS`; `SQL_NO_DATA` | — | a NULL parameter matches no row (captured) |
| `SQL_PARAM_INPUT_OUTPUT` / `SQL_PARAM_OUTPUT` parameter 2 on `{call usp_parameter_echo(?, ?)}`, execute | `SQL_SUCCESS`; output value 4, indicator 4 | — | real procedure write-back (captured) |

### Parameter arrays (ADR 0029)

| Call | Return | SQLSTATE | State |
|---|---|---|---|
| `SQLSetStmtAttr(stmt, SQL_ATTR_PARAMSET_SIZE, 1..=65535)` | `SQL_SUCCESS` | — | host-owned APD `SQL_DESC_ARRAY_SIZE`; no sidecar frame |
| `SQLSetStmtAttr(stmt, SQL_ATTR_PARAMSET_SIZE, 0 or 65536)` | `SQL_ERROR` | `HY024` | stored value unchanged |
| `SQLSetStmtAttr(stmt, SQL_ATTR_PARAM_BIND_TYPE, 0 or non-negative)` | `SQL_SUCCESS` | — | host-owned APD `SQL_DESC_BIND_TYPE` |
| `SQLSetStmtAttr(stmt, SQL_ATTR_PARAM_BIND_TYPE, negative)` | `SQL_ERROR` | `HY024` | stored value unchanged |
| `SQLSetStmtAttr(stmt, SQL_ATTR_PARAM_*_PTR, address or null)` | `SQL_SUCCESS` | — | host-owned APD/IPD header pointer; null allowed |
| `SQLGetStmtAttr` for the six ids | `SQL_SUCCESS` | — | `SQLULEN` for `PARAM_BIND_TYPE`/`PARAMSET_SIZE`; `SQLULEN *` for `PARAM_BIND_OFFSET_PTR`/`PARAMS_PROCESSED_PTR`; `SQLUSMALLINT *` for `PARAM_OPERATION_PTR`/`PARAM_STATUS_PTR`; null output pointer writes nothing |
| `SQLSetDescField(IPD, 0, SQL_DESC_ARRAY_SIZE, ...)` | `SQL_ERROR` | `HY091` | unchanged |
| `SQLSetDescField(IPD, 0, SQL_DESC_ROWS_PROCESSED_PTR, ptr)` | `SQL_SUCCESS` | — | IPD `rows_processed_width` = `SQLUINTEGER`; `SQL_ATTR_PARAMS_PROCESSED_PTR` sets `SQLULEN` |
| `SQLSetStmtAttr(SQL_ATTR_PARAMSET_SIZE, 2)` without the capability | `SQL_ERROR` | `HYC00` | stored value unchanged; no sidecar frame |
| `SQLSetStmtAttr(SQL_ATTR_PARAMSET_SIZE, 10)` with no bound parameter | `SQL_SUCCESS` | — | host-side; no sidecar frame |
| `SQLExecDirect`/`SQLExecute` with descriptor-set `SQL_DESC_ARRAY_SIZE` > 1 and a bound parameter without the capability | `SQL_ERROR` | `HYC00` | before any request |
| `SQLExecDirect`/`SQLExecute` with an array and the capability | `SQL_SUCCESS` | — | request carries `Parameter.values`; reply carries `parameter_rows` |
| `SQLExecDirect`/`SQLExecute` with an array and no bound parameter | `SQL_SUCCESS` | — | size ignored; no `values` |
| Operation array entry `SQL_PARAM_IGNORE`/`SQL_ROW_DELETED`/`SQL_ROW_UPDATED`/`SQL_ROW_ERROR` | skipped | — | status `SQL_PARAM_UNUSED` |
| Operation array entry `SQL_PARAM_PROCEED`/`SQL_ROW_SUCCESS`/`SQL_ROW_SUCCESS_WITH_INFO`/`SQL_ROW_ADDED` | proceeds | — | set executed |
| Operation array entry `SQL_ROW_NOROW` or unrecognized | proceeds | — | null-pointer default |
| All sets ignored | `SQL_SUCCESS` | — | no request; processed count 0; every status `SQL_PARAM_UNUSED` |
| Status array values | — | — | `SQL_PARAM_SUCCESS` 0, `SQL_PARAM_SUCCESS_WITH_INFO` 1, `SQL_PARAM_ERROR` 2, `SQL_PARAM_UNUSED` 3, `SQL_PARAM_DIAG_UNAVAILABLE` 4 |
| Processed count on success/with-info | — | — | number of sets processed including error sets |
| Processed count on `SQL_NO_DATA` | — | — | 0 |
| Processed count on a partial array | — | — | error set's original set number |
| Processed count on `SQL_NEED_DATA` | — | — | set number needing data |
| Processed count on a pre-execution error (`07002`, `HY000`) | — | — | 0 |
| Processed count on a host conversion error in set k | — | — | k (the failing set's original set number) |
| Null processed/status pointer | `SQL_SUCCESS` | — | writes nothing |
| Conversion error in set k | `SQL_ERROR` | conversion SQLSTATE | `SQL_DIAG_ROW_NUMBER` = k; no request; processed count k; status array not written |
| Marker-count mismatch | `SQL_ERROR` | `07002` | fewer-than host-local before any request; ordering/greater-than and per-parameter-number sidecar-owned; no `parameter_rows`; processed count 0; no status entries |
| Malformed request (both `value` and `values`, `values` without capability, ragged lengths, `values` on output-only, empty `values`) | `SQL_ERROR` | `HY000` | before any set executes; processed count 0; no status entries |
| Oversize parameter budget | `SQL_ERROR` | `HY090` (per-set budget) / `HY000` (final encoded length) | before enqueue |
| Malformed reply (`parameter_rows` on non-array execute, `row_number` 0/out of range/duplicate, invalid `status`, list longer than sets sent, top-level success with short list) | `SQL_ERROR` | `HY000` | statement state unchanged |
| Partial array (top-level error with non-empty short list) | `SQL_ERROR` | reply state | statuses for reported sets; `SQL_PARAM_UNUSED` for the rest; processed count = error set's original set number |
| Reply-size partial array (top-level `HY000`) | `SQL_ERROR` | `HY000` | statuses for reported sets; `SQL_PARAM_UNUSED` for the rest; processed count = last reported set's original set number |
| Per-row diagnostics | — | — | `SQL_DIAG_ROW_NUMBER` = original set number; `SQL_DIAG_COLUMN_NUMBER` = parameter number or `SQL_COLUMN_NUMBER_UNKNOWN`; `SQL_NO_ROW_NUMBER`/`SQL_NO_COLUMN_NUMBER` not associated; `MAX_RECORDS` 16 |
| `SQLMoreResults` on a per-set result set | `SQL_SUCCESS` | — | installs the next set's result/page; `SQL_NO_DATA` at the end |
| `SQLRowCount` after `SQLMoreResults` | `SQL_SUCCESS` | — | current set's count; `SQL_NO_DATA` after a zero-row intermediate searched DML |
| `SQLMoreResults` on an error batch item | `SQL_ERROR` | set's SQLSTATE | `SQL_DIAG_ROW_NUMBER` = original set number; a subsequent `SQLMoreResults` continues |
| Output parameters per set | `SQL_SUCCESS` | — | each set's `output_parameters` written at that set's address; null/absent sets `SQL_NULL_DATA`; output capability checked per set |
| Data-at-execution with arrays | `SQL_NEED_DATA` | — | processed pointer = set needing data; `SQLParamData` returns the scalar `ParameterValuePtr`; per-set assembly |
| `SQLGetInfo(SQL_PARAM_ARRAY_ROW_COUNTS)` / `SQL_PARAM_ARRAY_SELECTS` with the capability | `SQL_SUCCESS` | — | `SQL_PARC_BATCH` (1) / `SQL_PAS_BATCH` (1) |
| `SQLGetInfo(SQL_PARAM_ARRAY_ROW_COUNTS)` / `SQL_PARAM_ARRAY_SELECTS` without the capability | `SQL_SUCCESS` | — | 0 / 0 |
| `SQLGetInfo(SQL_PARAM_ARRAY_ROW_COUNTS)` / `SQL_PARAM_ARRAY_SELECTS` before connect or after disconnect | `SQL_ERROR` | `08003` | connection-scoped |

## Replay plan

- **Parameter-capture fixture commit.** The 35 captured scenarios (22 bind
  scenarios plus 13 execute scenarios) are in
  `function-baselines.json` and `REQUIRED_SCENARIOS`
  (`test-harness/src/function_baselines.rs`). The harness `DriverApi.bind_parameter`
  wrapper and the replay mapping in
  `test-harness/src/function_baseline_replay.rs` now carry the input/output kind,
  the value and indicator pointers, an optional `BufferLength`, and the full
  SQL-type symbol set (`SQL_TYPE(n)` plus the binary/wide/date-time family).
  Classification and outcome for each scenario:

| Scenario | Classification | Replay outcome |
|---|---|---|
| `bind_parameter_input_integer` | flex / portable | green in the golden set |
| `bind_parameter_input_character` | flex / portable | green in the golden set |
| `bind_parameter_rebind_same_number` | flex / portable | green in the golden set |
| `bind_parameter_parameter_number_grows_count` | flex / portable | green in the golden set |
| `bind_parameter_deferred_c_types` | flex / portable | green in the golden set |
| `bind_parameter_unknown_sql_type` | flex / portable | green in the golden set |
| `bind_parameter_null_value_null_data` | flex / portable | green in the golden set |
| `bind_parameter_null_value_data_at_exec` | flex / portable | green in the golden set |
| `bind_parameter_negative_decimal_digits_numeric` | flex / portable | green in the golden set |
| `bind_parameter_column_size_out_of_range_character` | flex / portable | green in the golden set |
| `bind_parameter_output_kind` | flex / portable | green in the golden set |
| `bind_parameter_input_output_kind` | flex / portable | green in the golden set |
| `bind_parameter_streamed_output_kinds` | flex / portable | `PENDING_REPLAY`: DM `HY105` at bind; host accepts the bind and implements the full streaming slice (`SQL_PARAM_DATA_AVAILABLE`, `SQLParamData`, `SQLGetData`, `SQLMoreResults`, deferred write-back); the DM capture remains invalid |
| `bind_parameter_null_indicator` | flex / portable | green in the golden set |
| `bind_parameter_null_value_ordinary_indicator` | flex / portable | `PENDING_REPLAY`: capture binds, host `HY009` |
| `bind_parameter_negative_decimal_digits_ignored` | flex / portable | green in the golden set |
| `bind_parameter_column_size_ignored_for_integer` | flex / portable | green in the golden set |
| `bind_parameter_parameter_number_zero` | flex / dm | not replayed |
| `bind_parameter_invalid_kind` | flex / dm | not replayed |
| `bind_parameter_unknown_value_type` | flex / dm | not replayed |
| `bind_parameter_negative_buffer_length` | flex / dm | not replayed |
| `bind_parameter_null_value_and_indicator` | flex / dm | not replayed |
| `bind_parameter_execute_character_integer` | flex / portable | green in the golden set |
| `bind_parameter_execute_integer` | flex / portable | green in the golden set |
| `bind_parameter_execute_double` | flex / portable | green in the golden set |
| `bind_parameter_execute_double_to_decimal` | flex / portable | green in the golden set |
| `bind_parameter_execute_float` | flex / portable | green in the golden set |
| `bind_parameter_execute_null` | flex / portable | green in the golden set |
| `bind_parameter_execute_character_varchar` | flex / portable | green in the golden set |
| `bind_parameter_execute_timestamp` | flex / portable | green in the golden set |
| `bind_parameter_execute_date_to_timestamp` | flex / portable | green in the golden set |
| `bind_parameter_execute_date` | flex / portable | `PENDING_REPLAY`: SQLSRV32 `HYC00` at bind, host `SQL_SUCCESS` (documented capture limitation) |
| `bind_parameter_execute_time` | flex / portable | `PENDING_REPLAY`: SQLSRV32 `HYC00` at bind, host `SQL_SUCCESS` (documented capture limitation) |
| `bind_parameter_execute_input_output_value` | flex / portable | green in the golden set |
| `bind_parameter_execute_output_value` | flex / portable | green in the golden set |
| `bind_parameter_execute_default_integer` | flex / portable | green in the golden set |
| `bind_parameter_execute_default_varchar` | flex / portable | green in the golden set |
| `bind_parameter_execute_default_decimal` | flex / portable | green in the golden set |
| `bind_parameter_execute_default_double` | flex / portable | green in the golden set |
| `bind_parameter_execute_default_float` | flex / portable | green in the golden set |
| `bind_parameter_execute_default_timestamp` | flex / portable | green in the golden set |
| `bind_parameter_execute_default_input_output` | flex / portable | green in the golden set |
| `bind_parameter_execute_default_output` | flex / portable | green in the golden set |
| `bind_parameter_execute_output_binary` | flex / portable | green in the golden set |
| `bind_parameter_execute_output_numeric` | flex / portable | green in the golden set (driver-defined output precision 38 matching the SQLSRV32 capture) |
| `bind_parameter_execute_output_guid` | flex / portable | `PENDING_REPLAY`: awaited replay data: the mock and Java sample need the `usp_parameter_guid_echo` procedure and a `SQL_GUID` output record before it can replay green |

- **Converter component pass capture (2026-12-23).** Eleven new scenarios in
  `Scenarios.Bind` (`bind_parameter_execute_default_*`,
  `bind_parameter_execute_output_binary/numeric/guid`) are captured from
  SQLSRV32 and merged into `test-data/expected/function-baselines.json`
  (`--capture <name>` merge mode; the full `functions --no-load` run exits 116
  on an unrelated pre-existing scenario in this environment). The output
  scenarios use the echo procedure and a new `usp_parameter_guid_echo`
  procedure; `Odbc32.cs` gains `SQL_GUID` and `ScenarioContext.cs` reads the
  full output buffer length for `SQL_C_DEFAULT`/`SQL_C_BINARY` fixed targets.
  All eleven are in `REQUIRED_SCENARIOS`; ten are green in the golden set and
  one remains `PENDING_REPLAY`: `bind_parameter_execute_output_guid` (awaited
  replay data: the mock and Java sample need the `usp_parameter_guid_echo`
  procedure and a `SQL_GUID` output record). The `SQL_C_NUMERIC` output
  precision is resolved: the struct's precision byte is driver-defined, the
  driver default is 38 matching the SQLSRV32 capture, and
  `bind_parameter_execute_output_numeric` replays green. No
  interval C scenario is captured: SQLSRV32 rejects interval SQL targets at
  bind with `HYC00`. No `SQLSetPos` scenario is captured: the baseline tool has
  no wrapper for it. The frozen matrix, expected outcomes, and output
  write-back rules are updated to D8, the output gate, D10/D13, and D1/D2.

- **Streamed parameter kinds and streaming slice (revised 2026-12-23, task
  `sql-bind-parameter-streamed-output`).** No new capture, `ScenarioDefinition`,
  `REQUIRED_SCENARIOS` entry, baseline change, golden-list entry, or
  `PENDING_REPLAY` entry. The existing `bind_parameter_streamed_output_kinds`
  stays `PENDING_REPLAY` with the updated reason: the legacy DM returns `HY105`
  at bind, while the host accepts the bind, maps kind 8/16 to wire 2/4, and
  implements the full streaming slice. The earlier bind-acceptance and `07007`
  tests remain; the two `HYC00` boundary tests are rewritten to the streaming
  behavior, and the new host-local streaming cases live in
  `test-harness/tests/statement_streamed_output.rs`; see
  `docs/test-specs/phase-3/sql-bind-parameter-streamed-kinds.md`.
- **Bound-value execute capture (2026-12-15, task
  `3-sql-bind-parameter-execute-capture`).** Thirteen scenarios in
  `Scenarios.Bind` prepare, bind a real typed C value, execute, and fetch or
  read the output write-back. `ScenarioContext` gains typed value seeding
  (`textValue`/`typedIntegerValue`/`doubleValue`/`floatValue`/`dateValue`/
  `timeValue`/`timestampValue`), an `inputOutputType` bind, and a `readOutputs`
  execute hook; `Odbc32` gains `SQL_REAL`, `SQL_TYPE_DATE`, `SQL_TYPE_TIME`.
  The replay mapping builds a `ParameterBinding` from the captured
  `typedValue` (new `float`/`date`/`time` variants and `input_output_type` in
  `parameter_baselines.rs`) and reads the execute write-back through the new
  `DriverApi.parameter_output`. Six replay green and are added to the pinned
  golden list; the seven in the table above are added to `PENDING_REPLAY`.
  The mock-modeling slice moves five of the seven (`character_varchar`,
  `timestamp`, `date_to_timestamp`, `input_output_value`, `output_value`) to
  the golden set; the golden set replays against both the mock and the Java
  sample, which model the same shapes. The two date/time capture deviations
  stay `PENDING_REPLAY`.
  The `SQL_TYPE_DATE`/`SQL_TYPE_TIME` bind rejection is a documented SQLSRV32
  limitation (`docs/archive/deferred.md`), not a host expectation.
  Reconciliation against the frozen matrix: the character-to-`SQL_INTEGER`
  `"3"` success, the approximate-to-approximate `3.0`, the approximate-to-exact
  truncation `3.4 → 3`, the float-to-`SQL_REAL`, the NULL binding, and the
  date-structure-to-`SQL_TYPE_TIMESTAMP` capture all agree with their
  `SQL_SUCCESS` rows. The only disagreement is the `SQL_C_TYPE_DATE`/
  `SQL_C_TYPE_TIME` to their same-family SQL target, where SQLSRV32 is more
  restrictive than the reference and the host; no expectation or `match`
  field changes.

- **ColumnSize/DecimalDigits validation scope.** This slice validates only the
  SQL types the reference maps (*ColumnSize* as `SQL_DESC_LENGTH`/`SQL_DESC_PRECISION`,
  *DecimalDigits* as the time/interval precision or the `SQL_NUMERIC`/`SQL_DECIMAL`
  scale) and ignores both arguments for every other type; an unrepresentable
  ignored *ColumnSize* records a representable APD placeholder. The two already
  captured scenarios `bind_parameter_negative_decimal_digits_ignored` and
  `bind_parameter_column_size_ignored_for_integer` move from `PENDING_REPLAY`
  to the golden set; the coder removes those two entries from the harness
  `PENDING_REPLAY` table in the implementation commit. The mapped `HY104`
  scenarios (`bind_parameter_negative_decimal_digits_numeric`,
  `bind_parameter_column_size_out_of_range_character`) stay golden and
  unchanged. No capture, `REQUIRED_SCENARIOS`, or baseline file changes.
- **Null-indicator acceptance (follow-up implementation slice).** The reference
  accepts a null `StrLen_or_IndPtr` with a non-null `ParameterValuePtr` for
  input and input/output parameters (and for output, where the indicator is
  ignored at input), assuming a non-NULL value and NUL-terminated character and
  binary data. `bind_parameter_null_indicator` moves from `PENDING_REPLAY` to
  the golden set and replays green once the host accepts it; the coder removes
  its harness `PENDING_REPLAY` entry in that commit.
  `bind_parameter_null_value_ordinary_indicator` stays `PENDING_REPLAY` with
  the host-defined `HY009` reason. This slice adds no capture and changes
  neither baseline file nor `REQUIRED_SCENARIOS`.
- **Output-parameter write-back slice.** No capture is added: the execution
  oracle is reference-derived (the SQLExecute output rows and the SQL-to-C
  contract above) and mock-verified. `bind_parameter_output_kind` and
  `bind_parameter_input_output_kind` move from `PENDING_REPLAY` to the golden
  set; `bind_parameter_streamed_output_kinds` stays pending because the DM
  captures `HY105` while the reference defines the kinds and the host
  implements the full streaming slice (see
  `docs/test-specs/phase-3/sql-bind-parameter-streamed-kinds.md`).
  `REQUIRED_SCENARIOS` and both baseline files are
  unchanged. The direct SDK tests listed under "Scenarios" were the red-first
  contract for that slice: they failed before the proto fields, capability
  negotiation, host write-back, and the mock convention landed. They are green
  now, and the narrowed write-back gate defers to `to_c::convert`.
- **Output NULL with a null indicator is `22002` (red-first revision,
  2026-12-15).** The three direct SDK tests
  `output_parameter_null_with_a_null_indicator_is_22002`,
  `input_output_parameter_null_with_a_null_indicator_is_22002`, and
  `output_parameter_absent_record_with_a_null_indicator_is_22002` were the
  red-first contract for the corrected write-back rule: each failed while the
  host returned `SQL_SUCCESS` with no indicator to write. They are green now
  with the `22002` rule landed.
  `output_parameter_value_with_a_null_indicator_writes_the_value` stays green
  (the rule is only for NULL data). The
  existing both-null discard and non-NULL output tests stay green. No capture, `ScenarioDefinition`,
  `REQUIRED_SCENARIOS` entry, golden-list entry, or `PENDING_REPLAY` entry is
  added: the rule is reference-derived. The 2026-12-15 bound-value capture now
  covers the successful procedure output write-back (see "Captured SQL Server
  scenarios"), but it does not exercise this `22002` rule.
- **Cross-implementation parameter fixture.** `parameter-baselines.json` is
  hand-authored, not a capture, so it adds no `ScenarioDefinition`, no
  `REQUIRED_SCENARIOS` entry, and no golden-list or `PENDING_REPLAY` change.
  Its two cases are portable (host binding plus sidecar substitution) and their
  outcome is green in the new `--parameters` tier against the mock, the
  in-process CSV server, and every sample sidecar; the runner flag does not
  exist yet, so the coder adds it before they pass. `--replay` and `--queries`
  stay unchanged.
- The separate Phase 0 marker fixture (`docs/test-specs/phase-0/sql-prepare.md`)
  adds seven `ScenarioDefinition`s and `REQUIRED_SCENARIOS` entries; they are
  flex/portable and replay green on the existing `SQLNumParams`/
  `SQLDescribeParam` mappings, so this slice adds no golden entry for them. The
  character-to-exact-numeric and character-to-timestamp slice adds no
  `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no golden-list or
  `PENDING_REPLAY` change.
- The three direct-execute describe scenarios are direct SDK conformance tests,
  not captures, so `REQUIRED_SCENARIOS` and the capture files stay unchanged.
  They were the red-first contract for that slice: each one failed at its first
  assertion until the direct execution state was retained; they are green now,
  while the prepared-statement describe tests stay green.
- `DriverApi` surface: the harness gains free functions `bind_parameter`,
  `num_params`, and `describe_param`; the ABI tier resolves the three exports by
  name in `bind_parameter_through_the_dll`. The conversion tests reuse the
  existing `bind_parameter`, `prepare`, `exec_direct`, and `execute` wrappers.
  The output tests need no new wrapper: `bind_parameter` already carries
  `input_output_type` and nullable value/indicator pointers, and the write-back
  is observed through the caller's buffer and indicator.
- Replay test location and scenario filter: the conversions are the direct
  conformance file `test-harness/tests/statement_parameter_conversions.rs`; no
  replay filter applies. The shipped conversion cases and the round-2
  corrections listed below are green.
- **Frozen C-to-SQL matrix.** Until 2026-12-15 the capture tool never
  executed a parameterized statement; the bound-value execute capture now
  pins the character/numeric/approximate/NULL success paths and the temporal
  date-to-timestamp pair against SQL Server, while the remaining rows under
  "Frozen C-to-SQL input-conversion matrix" stay asserted in the direct SDK
  conformance test
  `test-harness/tests/statement_parameter_conversions.rs`, grouped by family and
  state (the mapping is listed in that section). Every row is `host-local (SDK)`
  and mock-verified. The conversion slice itself added no `ScenarioDefinition`,
  `REQUIRED_SCENARIOS` entry, golden-list entry, or `PENDING_REPLAY` entry; the
  2026-12-15 bound-value execute capture adds the scenarios listed in
  "Captured SQL Server scenarios". The shipped matrix is
  green on the current tree. The round-2 reference corrections added four
  red-first tests: `bind_parameter_guid_character_target_success` (D12, now
  green), `bind_parameter_exact_numeric_to_multi_field_interval_is_undefined`,
  `bind_parameter_interval_sources_reject_approximate_and_multi_field_exact_targets`,
  and `bind_parameter_data_at_execution_pair_check_precedes_the_deferred_c_type`.
  They were red until the pair classification changed (GUID character targets
  and `SQL_GUID` are defined pairs, implemented under D12; an exact numeric
  source to a multi-field interval is `07006`; an interval source to an
  approximate or multi-field exact target is `07006`; and the DAE pair check
  runs before the deferred-C-type decode). The timestamp-literal-to-`SQL_TYPE_TIME` `22008` boundary added to
  `bind_parameter_character_timestamp_fractional_seconds_beyond_the_precision_is_22008`
  is green now. The binary-to-binary success rows are host-unit-tested in the
  conversion module because the mock and samples do not model binary parameter
  literals; the direct SDK test covers binary-to-character and binary-to-fixed
  targets.
- **ODBC 2.x temporal C identifiers (regression fixture, 2026-12-15).**
  `SQL_C_DATE` (9), `SQL_C_TIME` (10), and `SQL_C_TIMESTAMP` (11) are accepted
  as `ValueType` by the production path landed with
  `3-sql-bind-parameter-input-conversion` (`is_known_c_type`, `c_type_size`,
  and `source_family`), so this fixture freezes that contract and the coder
  changes no behavior. No SQL Server capture is added or allowed (SQLSRV32
  rejects the date/time parameter targets, recorded above); no
  `ScenarioDefinition`, `REQUIRED_SCENARIOS` entry, capture file, golden-list
  entry, or `PENDING_REPLAY` entry is added. The rows are host-local direct SDK
  assertions: the six success rows already pass in
  `bind_parameter_odbc2_temporal_c_identifiers_share_the_temporal_rows`, the
  coder adds the undefined `SQL_C_DATE -> SQL_TYPE_TIME` `07006` assertion to
  that test, and the APD row is asserted by the
  `bind_parameter_accepts_odbc2_temporal_c_types` and
  `bind_parameter_apd_reports_odbc2_temporal_c_type_fields` unit tests in
  `sdk/src/odbc/ffi/statement/mod.rs`. Outcome: every row is `host-local (SDK)` /
  `host-local (SDK unit)`; replay classification does not apply because none is
  a captured `ScenarioDefinition`. The APD row now freezes all three reference
  fields (`SQL_DESC_TYPE` = `SQL_DATETIME`, `SQL_DESC_CONCISE_TYPE` = 9/10/11,
  `SQL_DESC_DATETIME_INTERVAL_CODE` = 1/2/3) plus `SQL_DESC_OCTET_LENGTH` =
  6/6/16; the descriptor fix is the separate slice below.
- **APD/ARD/IPD datetime descriptor reporting (task
  `3-sql-bind-parameter-apd-datetime-fields`, 2026-12-19).** This slice closes
  `DEF-2026-12-15-the-apd-reports-the-concise-type-for-sql`. It is host-local
  descriptor reporting: no wire change, no SQL Server capture, no
  `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no baseline change, no
  golden-list entry, and no `PENDING_REPLAY` entry. The red-first contract was
  the three direct SDK tests in `test-harness/tests/statement_descriptor.rs`:
  `bind_parameter_apd_reports_datetime_descriptor_fields`,
  `bind_col_ard_reports_datetime_descriptor_fields`, and
  `bind_parameter_ipd_reports_datetime_descriptor_fields`. Each failed at its
  first assertion before `SQL_DESC_TYPE` reported `SQL_DATETIME` (9) and
  `SQL_DESC_DATETIME_INTERVAL_CODE` reported 1/2/3 on both the field and record
  paths for the 2.x identifiers, i.e. before `ColumnFamily::of`,
  `derived_datetime_interval_code`, and `descriptor_numeric` in
  `sdk/src/odbc/descriptor/` recognized both identifier families. They are green
  now, the unit tests in `sdk/src/odbc/ffi/statement/mod.rs` are extended, and
  the deferred entry is closed. The reference decides every field; the capture
  is silent on descriptor fields.
- **`ParameterNumber` host cap (memory-audit M3).** The bind rejects a number
  above `SQLSMALLINT::MAX` (32767) with `SQL_ERROR`/`07009` instead of growing
  the APD/IPD record lists to the application's index. It is a host cap, not a
  capture deviation (a capture cannot exercise a 65535-parameter bind and the
  reference is silent above the `SQL_DESC_COUNT` range). The red-first contract
  was the unit
  `descriptor.rs::bind_parameter_rejects_a_parameter_number_above_the_host_cap`
  and the SDK test
  `bind_parameter_rejects_a_parameter_number_above_the_host_cap` in
  `test-harness/tests/statement_bind_parameter.rs`; both have landed. No
  `ScenarioDefinition`, `REQUIRED_SCENARIOS` entry,
  baseline change, mock change, golden-list entry, or `PENDING_REPLAY` entry is
  added.
- **Parameter arrays and multi-row execute (ADR 0029, task
  `parameter-arrays`).** No SQL Server capture, no `ScenarioDefinition`, no
  `REQUIRED_SCENARIOS` entry, no baseline change, no golden-list entry, and no
  `PENDING_REPLAY` entry. The tests are direct SDK conformance tests against
  the mock: the new `test-harness/tests/statement_parameter_arrays.rs`, the
  updated `test-harness/tests/statement_attributes.rs` (the six host-owned
  attributes, the capability gate, and the array-size tests), the mock unit
  tests in `test-harness/src/bin/mock_sidecar/mod.rs`, and the Java tests in
  `samples/java-sample/`. The mock and the Java sample advertise
  `HelloResponse.supports_parameter_arrays = 22` and handle `Parameter.values`;
  the Rust and C# CSV starters keep the bit false and return `HYC00` for every
  statement attribute. The phase-10 Part 4 4.7–4.10 gate disposition is revised
  in this fixture commit to the capability-gated array path. The tests were
  red-first until the slices landed: Slice 1 (host-owned attributes, capability
  bits, wire shape, mock/samples/server-crate, attribute tests, operation
  array), Slice 2 (per-set results and row counts through the batch queue,
  `SQLGetInfo` values), Slice 3 (per-set output-parameter write-back and
  data-at-execution with arrays), and Slice 4 (docs). The interim Slice 1
  `HYC00` gate for data-at-execution and output-capable arrays is not pinned as
  final behavior; the task implements Slice 3, so the final tests expect the
  full array path. The deferred entry
  `DEF-2026-12-17-parameter-arrays-are-single-row-an-apd-a` is closed by lane
  2's `close-deferred-entries-lane1`; this task does not edit
  `docs/archive/deferred/open.md` or `docs/archive/deferred/archive/2026-12.md`.
- Assertions: direct return codes and `SQLSTATE`s; a successful conversion
  reaches the mock (a non-empty page, or the looked-up row for a scale-zero
  decimal), and a rejected conversion leaves the mock report file unchanged.
  The describe tests read the mock's deterministic per-parameter records. The
  output tests read the caller's buffer and indicator after the execute, assert
  the mock's deterministic `output-<n>`/`40 + n` values, and compare the report
  file to prove the capability rejection and the failed-reply path sent no
  write-back-producing frame.
- **Deferred closeout: host-local `07002` (2026-12-24, task
  `sqlprepare-deferred-closeout`, DEF-1
  `DEF-2026-12-02-parameter-markers-are-captured-bind-exec`).** No capture,
  `ScenarioDefinition`, `REQUIRED_SCENARIOS` entry, baseline change,
  golden-list entry, or `PENDING_REPLAY` entry. The new direct SDK tests (the
  coder implements them) are: host-local `07002` with no request for
  `SQLExecDirect` and for `SQLExecute` on a prepared marker statement with
  fewer bindings; data-at-execution and output-only bindings counted as bound
  (1 marker + 1 DAE → `SQL_NEED_DATA`, 2 markers + 1 DAE → `07002`; output-only
  on a marker-free query and on `{call usp_parameter_echo(?, ?)}` succeed); a
  `?` inside a literal or comment does not trigger `07002`; and the existing
  parameter-array `07002` tests (processed count 0, no status entries, no
  request). The existing `the_mock_rejects_a_marker_count_mismatch` test now
  hits the host-local path for its fewer-than cases; the mock's own `07002`
  stays reachable for the ordering/greater-than cases and the array
  per-parameter-number mismatch. No scenario classification changes.

## Conflicts / pending

- **All three Phase 3 functions now have a SQL Server capture.** The Phase 0
  marker fixture (`docs/test-specs/phase-0/sql-prepare.md`) adds the
  `SQLNumParams` and `SQLDescribeParam` P/Invoke wrappers and captures seven
  prepared/direct scenarios. The parameter-capture slice adds the
  `SQLBindParameter` wrapper constants and `ScenarioContext.BindParameter`
  arguments and captures 22 scenarios through SQL Server's `SQLSRV32` driver
  (driver version 10.00.26100). The capture confirms the successful bind paths,
  the `07009`/`HY003`/`HY004`/`HY009`/`HY090`/`HY104`/`HY105` argument gates
  (`07009`, `HY009`, `HY090`, `HY105`, and the captured `HY003` are DM-screened),
  and the value/indicator acceptance rules below. The 2026-12-15 slice adds
  thirteen bound-value execute scenarios (character, numeric, approximate,
  NULL, temporal, and procedure input/output and output write-back); eleven
  replay green against the mock and two (`bind_parameter_execute_date` and
  `bind_parameter_execute_time`) are `PENDING_REPLAY` for the SQLSRV32
  capture deviation. Recorded in `docs/archive/deferred.md`.
- **SQLSRV32 rejects the date/time SQL parameter targets (closed documented
  capture limitation).** The captured
  `SQLBindParameter(SQL_C_TYPE_DATE → SQL_TYPE_DATE)` (91) and
  `(SQL_C_TYPE_TIME → SQL_TYPE_TIME)` (92) return `SQL_ERROR`/`HYC00` ("optional
  feature not implemented"); the ODBC 2.x `SQL_DATE`/`SQL_TIME` spellings are
  rejected the same way, and only `SQL_TYPE_TIMESTAMP` binds. The
  SQLBindParameter reference's `HYC00` covers a valid ODBC SQL type the data
  source does not support, so the rejection is SQLSRV32's limitation; the host
  implements both pairs. The scenarios stop at the failed
  bind and stay `PENDING_REPLAY`.
  `DEF-2026-12-15-sqlsrv32-rejects-the-sql-type-date-sql-t` closes as a
  documented capture limitation with no host change.
- **APD/ARD/IPD datetime descriptor reporting (resolved, 2026-12-19).** The
  `SQLBindParameter` `ValueType` section says verbatim: "If the *ValueType*
  argument is one of the datetime data types, the SQL_DESC_TYPE field of the
  *ParameterNumber* record of the APD is set to SQL_DATETIME, the
  SQL_DESC_CONCISE_TYPE field of the *ParameterNumber* record of the APD is set
  to the concise datetime C data type, and the SQL_DESC_DATETIME_INTERVAL_CODE
  field of the *ParameterNumber* record is set to a subcode for the specific
  datetime data type." The `ParameterType` section and the `SQLBindCol`
  argument mappings state the same rule for the IPD and ARD, and
  `SQLSetDescField` defines `SQL_DESC_TYPE` as the verbose `SQL_DATETIME`/
  `SQL_INTERVAL` with the subcode in `SQL_DESC_DATETIME_INTERVAL_CODE`. The
  host previously reported the concise value for `SQL_DESC_TYPE` on the APD,
  ARD, and IPD through `SQLGetDescField` (91/92/93 or 9/10/11), answered `HY091`
  for `SQL_DESC_DATETIME_INTERVAL_CODE`, and treated 9/10/11 as non-datetime in
  `SQLGetDescRec` (`TypePtr` 9/10/11, `SubTypePtr` 0). The resolved rule is
  under "Resolved descriptor-reporting rules": both identifier families report
  `SQL_DESC_TYPE` = `SQL_DATETIME` (9), `SQL_DESC_CONCISE_TYPE` = the concise
  type, and `SQL_DESC_DATETIME_INTERVAL_CODE` = 1/2/3 on the APD, ARD, and IPD,
  and `SQLGetDescRec`/`SQLGetDescRecW` report `TypePtr` = 9 and `SubTypePtr` =
  1/2/3. The implementation extends `ColumnFamily::of`,
  `derived_datetime_interval_code`, and `descriptor_numeric` in
  `sdk/src/odbc/descriptor/`; the coder closes
  `DEF-2026-12-15-the-apd-reports-the-concise-type-for-sql` in the
  implementation commit. This is a host-versus-reference gap, not a capture
  deviation, so no `PENDING_REPLAY` entry, capture, or baseline change applies.
- **IPD `ColumnSize`/`DecimalDigits` reporting (resolved, 2026-12-19).** The
  `SQLBindParameter` `ColumnSize` section says verbatim: "If *ParameterType*
  is SQL_CHAR, SQL_VARCHAR, SQL_LONGVARCHAR, SQL_BINARY, SQL_VARBINARY,
  SQL_LONGVARBINARY, or one of the concise SQL datetime or interval data
  types, the SQL_DESC_LENGTH field of the IPD is set to the value of
  *ColumnSize*." and "If *ParameterType* is SQL_DECIMAL, SQL_NUMERIC,
  SQL_FLOAT, SQL_REAL, or SQL_DOUBLE, the SQL_DESC_PRECISION field of the IPD
  is set to the value of *ColumnSize*." The `DecimalDigits` section says
  verbatim: "If *ParameterType* is SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP,
  SQL_INTERVAL_SECOND, SQL_INTERVAL_DAY_TO_SECOND,
  SQL_INTERVAL_HOUR_TO_SECOND, or SQL_INTERVAL_MINUTE_TO_SECOND, the
  SQL_DESC_PRECISION field of the IPD is set to *DecimalDigits*. If
  *ParameterType* is SQL_NUMERIC or SQL_DECIMAL, the SQL_DESC_SCALE field of
  the IPD is set to *DecimalDigits*. For all other data types, the
  *DecimalDigits* argument is ignored." The host previously reported 0 for the
  IPD `SQL_DESC_LENGTH`/`SQL_DESC_PRECISION`/`SQL_DESC_SCALE` of a
  `SQLBindParameter` binding because `binding_numeric` returned only the type
  fields for the IPD. The resolved rule is under "Resolved IPD
  `ColumnSize`/`DecimalDigits` reporting rules": `SQL_DESC_LENGTH` =
  `ColumnSize` for character/binary/concise datetime/interval,
  `SQL_DESC_PRECISION` = `ColumnSize` for the five numeric types and
  `DecimalDigits` for time/timestamp/seconds-bearing interval,
  `SQL_DESC_SCALE` = `DecimalDigits` for `SQL_NUMERIC`/`SQL_DECIMAL`, and 0
  for ignored types. The 2.x `SQL_TIME`/`SQL_TIMESTAMP` aliases follow the 3.x
  rule and are validated like the 3.x types: a negative `DecimalDigits` with
  `SQL_TIME` (10) or `SQL_TIMESTAMP` (11) is `SQL_ERROR`/`HY104` (closing
  `DEF-2026-12-19-decimal-digits-validation-misses-2x-time-types`). The coder
  closes
  `DEF-2026-12-19-ipd-does-not-report-column-size-and-decimal-digits` in the
  implementation commit. This is a host-versus-reference gap, not a capture
  deviation, so no `PENDING_REPLAY` entry, capture, or baseline change applies.
- **Bound-value execute mock modeling (resolved).** The mock sidecar and the
  Java sample (`samples/java-sample/`) now model the text-equality
  (`name = ?`), timestamp-equality (`created_at = ?`), date-cast
  (`cast(created_at as date) = ?`), and `{call usp_parameter_echo(?, ?)}`
  echo-procedure shapes under "Bound-value execute statement modeling (mock and
  Java sample)"; the Java sample models the same shapes so `replay-java` and
  `lifecycle-java` stay green under `--strict-acceptance`. The five scenarios
  those shapes cover (`bind_parameter_execute_character_varchar`,
  `bind_parameter_execute_timestamp`, `bind_parameter_execute_date_to_timestamp`,
  `bind_parameter_execute_input_output_value`, and
  `bind_parameter_execute_output_value`) move from `PENDING_REPLAY` to the
  golden set; the coder removes their `PENDING_REPLAY` entries and adds the
  golden-list entries in the implementation commit. The two date/time-target
  scenarios stay `PENDING_REPLAY` for the SQLSRV32 `HYC00` capture deviation
  above. No `match` field is weakened.
- **`SQLDescribeParam` metadata is data-source-defined.** The SQL Server
  capture reports `SQL_INTEGER` size 10, digits 0, `SQL_NO_NULLS` for
  `customer_id = ?` and `SQL_BIT` size 1, digits 0, `SQL_NO_NULLS` for
  `active = ?`. The reference reads these values from the IPD "as defined by
  the data source", so the mock's `VARCHAR(10 * n)`/nullable record is the
  sidecar's convention, not a SQL Server parity requirement. The Phase 0 marker
  scenarios therefore match only the `SQLDescribeParam` return code, and the
  SQL Server records are evidence, not a portable contract.
- **`SQLNumParams` counts the prepared text.** The reference defines the answer
  as the IPD `SQL_DESC_COUNT`, i.e. the number of parameter markers the
  statement contains. The host has the prepared text and scans it (skipping
  literals, delimited identifiers, and comments), so the count is available
  without a sidecar request; a sidecar-side count would be redundant.
- **`SQLNumParams` requires `SQLPrepare`.** The reference's argument rules say
  it can be called only after `SQLPrepare`; its `HY010` row also names
  `SQLExecDirect`. The host follows the argument rule, so a directly executed
  statement is `HY010`.
- **`SQLDescribeParam` needs a sidecar that parses markers.**
  The reference reads `SQL_DESC_CONCISE_TYPE`/`SQL_DESC_NULLABLE` from the IPD,
  which the driver normally populates from the data source. The host forwards
  `describe_param` and reports the sidecar's record. The sidecar parses the
  markers of the statement's prepared or directly executed text; the mock does
  so, and the three CSV samples parse markers the same way and substitute bound
  values like the mock.
- **`SQLDescribeParam` after `SQLExecDirect` is permitted while the direct
  execution state is live.** The reference's `HY010` row covers only a call
  made before `SQLPrepare` or `SQLExecDirect`, so a successful direct execute
  is describable and the sidecar parses the directly executed text's markers.
  A directly executed statement is `HY010` again before any prepare/execute,
  after `SQLCloseCursor` or `SQLFreeStmt(SQL_CLOSE)` returns it to idle, and
  after a failed `SQLExecDirect`. A prepared statement's describe behavior is
  unchanged.
- **A null `ParameterValuePtr` is a NULL/DAE parameter, not an unbind.** The
  reference allows a null value pointer when `*StrLen_or_IndPtr` is
  `SQL_NULL_DATA` or a data-at-execution marker. This driver reports `HY009`
  for an ordinary indicator; the reference defines that state only for both
  null pointers, so the answer is host-defined and the capture's successful
  bind is recorded as a `PENDING_REPLAY` deviation. Bindings are cleared with
  `SQLFreeStmt(SQL_RESET_PARAMS)` (or by setting the APD `SQL_DESC_COUNT` to 0),
  not by a null value pointer.
- **A null `StrLen_or_IndPtr` with a non-null value is accepted (implementation
  slice).** The reference's `HY009` covers a null value pointer *and* a null
  indicator, but it also states that a null indicator means every input value is
  non-NULL and character and binary data is null-terminated; the `HY009` row
  excepts `SQL_PARAM_OUTPUT`, whose indicator is "Ignored at input". The rule
  therefore covers the input value of input and input/output parameters, and a
  null indicator with a non-null output value is accepted as well. At
  `SQLExecDirect`/`SQLExecute` the binding is read as a non-NULL value:
  `SQL_C_CHAR`/`SQL_C_WCHAR` data is read to its NUL terminator (`SQL_NTS`) and
  a fixed-size C type at its C size, the rule `SQLBindCol` already applies for a
  null indicator. The capture agrees: `SQLSRV32` binds a null `StrLen_or_IndPtr`
  with a non-null value successfully (`bind_parameter_null_indicator`). The host
  accepts it, so the scenario is golden, the harness `PENDING_REPLAY` entry is
  removed, and the `docs/archive/deferred.md` entry is retired. The remaining
  host-defined deviation is a null value pointer with an ordinary indicator
  (`bind_parameter_null_value_ordinary_indicator`), which stays
  `PENDING_REPLAY`. A `docs/archive/agent-changes/` proposal carries the updated
  `.claude/rules/odbc-behavior.md` `SQLBindParameter` bullet.
- **Output parameters are implemented; the streamed kinds implement the full
  streaming slice (revised 2026-12-23).** This slice makes
  `SQL_PARAM_OUTPUT` and `SQL_PARAM_INPUT_OUTPUT` bind and write the returned
  value back through the SQLGetData SQL-to-C matrix, so
  `bind_parameter_output_kind` and `bind_parameter_input_output_kind` move to
  the golden set. The reference defines the streamed kinds:
  `SQL_PARAM_INPUT_OUTPUT_STREAM` and `SQL_PARAM_OUTPUT_STREAM` bind, enforce
  the execute-time `07007` rule for kind 8, map kind 8 to wire
  `input_output_type = 2` and kind 16 to `4`, and implement
  `SQL_PARAM_DATA_AVAILABLE`, `SQLParamData`, `SQLGetData` on parameters,
  `SQLMoreResults`, deferred bound write-back, parameter arrays, and the state
  gate (see `docs/test-specs/phase-3/sql-bind-parameter-streamed-kinds.md`). The
  capture's legacy Driver Manager rejects them with `HY105` even though the
  reference notes "the driver manager will not generate an error for an invalid
  SQL type", so `bind_parameter_streamed_output_kinds` stays `PENDING_REPLAY`
  with the updated reason. A NULL value
  with a data-at-execution marker is accepted at bind
  (`bind_parameter_null_value_data_at_exec` replays green) and executes through
  the exported `SQLParamData`/`SQLPutData` (`SQL_NEED_DATA`).
- **The output write-back uses the SQL-to-C contract, not a new one.** The
  SQLExecute reference's `01004`, `01S07`, `07006`, `22003`, and `01004` rows
  describe the same outcomes as the SQL-to-C tables, so the host reuses the
  existing SQLGetData matrix: the remaining D3-deferred pair (exact numeric to
  a single-field interval C target) is `HYC00`, an undefined conversion is
  `07006`, whole-digit loss is `22003`, fractional truncation is `01S07`, and
  right truncation is `01004`. `22002` (NULL output with a null
  indicator) **is** reachable: a null `StrLen_or_IndPtr` with a non-null value
  is accepted at bind, so a NULL returned cell or an absent record leaves no
  indicator buffer to receive `SQL_NULL_DATA` and the write-back is
  `SQL_ERROR`/`22002` (see "Write-back rules"), while the both-null
  `SQL_PARAM_OUTPUT` discard still succeeds without writing. This fixture was
  revised on 2026-12-15 because the earlier prose claimed `22002` was
  unreachable, contradicting the digest's `22002` row.
- **Output support is capability-negotiated, not a protocol bump.** The new
  `input_output_type`, `output_parameters`, and `supports_output_parameters`
  fields are additive; protocol version stays 1, an old sidecar ignores them,
  and the host treats a sidecar that did not advertise response support as
  non-supporting (`HYC00` at execute before any frame). A sidecar that cannot
  return a value may omit the record, which the host treats as
  `SQL_NULL_DATA`.
- **`DecimalDigits`/`ColumnSize` validation is scoped to the mapped types
  (resolved).** The reference ignores `DecimalDigits` "for all other data types"
  and `ColumnSize` for every SQL type not in its two mapping bullets, and the
  capture agrees: `SQLSRV32` binds `SQL_INTEGER` with `DecimalDigits = -1` and
  with a `ColumnSize` of `SQLULEN` max successfully. The host now validates
  both arguments only for the mapped families (see "Validation scope") and
  ignores them otherwise; an unrepresentable ignored `ColumnSize` records a
  representable APD placeholder, and the value is unused. Both captured
  scenarios are golden, and the mapped `HY104` cases (`SQL_DECIMAL` scale and
  `SQL_VARCHAR` precision) remain unchanged. This closes the prior deviation;
  the architect retires the matching `docs/archive/deferred.md` entry.
- **Driver-Manager-screened SQLSTATEs.** `07009`, `HY009`, and `HY105` are marked
  "(DM)" in the reference. The Driver Manager screens them before the driver for
  DM callers; the host also enforces them directly so direct-FFI callers see the
  same answer, as with the existing `HY095` `SQLGetFunctions` path. The capture
  records the DM's answers: `07009` for parameter number 0, `HY105` for an
  invalid kind (the legacy DM also returns `HY105` for the streamed kinds,
  which the reference defines; the host accepts them at bind and implements the
  full streaming slice), and `HY009` for both-null
  value/indicator pointers.
  It also shows the DM rejecting an unknown `ValueType` with `HY003` before the
  driver, although the reference assigns that check to the driver; the scenario
  is flex/dm because the recorded answer is the DM's.
- **GUID targets: the function-specific table governs footnote [k] (resolved).**
  The C Data Types footnote [k] says "SQL\_C\_GUID can be converted only to
  SQL\_CHAR or SQL\_WCHAR", while the function-specific C to SQL: GUID table
  names all six character SQL types and `SQL_GUID`. The function-specific table
  governs (the same precedence the exact-numeric `22001` case uses), so
  `SQL_C_GUID` to `SQL_VARCHAR`/`SQL_WVARCHAR`/`SQL_LONGVARCHAR`/
  `SQL_WLONGVARCHAR` and to `SQL_GUID` are defined pairs. They convert
  (D12, implemented); only a target outside the table is `07006`.
- **Exact numeric and interval multi-field boundaries (resolved).** Footnote [a]
  of C to SQL: Numeric limits exact-numeric interval targets to the six
  single-field types, so `SQL_C_LONG -> SQL_INTERVAL_DAY_TO_SECOND` is
  `07006`. The interval tables list character, interval, and single-field exact
  numeric targets, so an interval C source to `SQL_REAL` and a multi-field C
  interval to `SQL_INTEGER` are `07006`; the SQL to C: Day-Time Intervals table
  states the same "Interval precision was not a single field -> 07006"
  boundary.
- **Exact-numeric whole-digit loss: `22001` or `22003`?** The C to SQL: Character
  table lists `22001` for "Conversion of data would result in loss of whole (as
  opposed to fractional) digits"; Rules for Conversions lists `22003` for "a
  loss of significant digits", and the C to SQL Data Conversion Examples show
  `22003` for `SQL_C_CHAR "1234.56"` into a four-byte `SQL_DECIMAL` column.
  Precedence: the per-C-type character table is the function-specific
  `SQLBindParameter` input-conversion contract and governs; the generic Rules
  page and its example are the conflicting source and are recorded here, not
  followed. This slice therefore reports `22001` for both fractional truncation
  and loss of whole digits on `SQL_DECIMAL`/`SQL_NUMERIC`, matching the
  established character-to-integer path. `22003` remains only for a value
  outside the driver's representable numeric domain (the 39-digit /
  unscaled-overflow case), consistent with ADR 0004's out-of-range value.
- **Character-to-timestamp invalid calendar has no separate SQLSTATE.** The
  C to SQL: Character table's `SQL_TYPE_TIMESTAMP` row gives `22018` for "Data
  value is not a valid *ODBC-date-literal*, *ODBC-time-literal*, or
  *ODBC-timestamp-literal*" and `22008` for a truncated fractional-seconds
  portion; it has no calendar-range row for a character source. The `22007` rows
  belong to the C to SQL: Timestamp table, which describes the
  `SQL_C_TYPE_TIMESTAMP` structure. This driver therefore reports `22018` for
  both a malformed format and an invalid calendar field in character text. The
  reference is silent on a character-source calendar SQLSTATE; no rule is
  invented beyond the table's last row.
- **A time-literal timestamp uses the current date.** C to SQL: Character
  footnote [d] says "The date portion of the timestamp is set to the current
  date"; that date is driver-defined, so the test asserts only the successful
  conversion, not the date.
- **Remaining deferred conversion.** Only one defined pair remains `HYC00`:
  exact numeric sources to the single-field interval SQL targets (D3,
  policy-declined). The previously deferred slices have landed: date/time SQL
  targets and binary values (follow-up implementation), approximate-to-decimal,
  character-to-binary (D9), `SQL_C_NUMERIC` input (D11), `SQL_C_GUID` input
  (D12), interval C sources (D13), and `SQL_C_DEFAULT` resolution (D8, this
  task). Every undefined pair is `07006`.
- **Data-at-execution is implemented, not `HYC00` (frozen-row correction,
  2026-12-15).** `SQLParamData` and `SQLPutData` were exported and the
  data-at-execution input path landed in `feat/param-data-put-data`
  (`docs/archive/deferred.md`, 2026-12-12): an `SQL_PARAM_INPUT` binding with
  `SQL_DATA_AT_EXEC` enters `SQL_NEED_DATA` at `SQLExecute`, sends no frame
  until the value is supplied, and executes on the final `SQLParamData`. The
  frozen matrix row `bind_parameter_input_data_at_execution_deferred` therefore
  expects `SQL_NEED_DATA` (input in parts), not `SQL_ERROR`/`HYC00`; the earlier
  `HYC00` wording was stale. The direct test
  `bind_parameter_data_at_execution_is_input_in_parts` asserts the reference
  behavior and is green on the current tree. No capture is involved.
- **Binary-to-binary success is host-unit-tested (no mock change).** The mock's
  `parameter_literal` answers `HYC00` for a binary parameter value
  (`Some(value::Kind::Binary(_))`), and the mock and samples deliberately share
  that behavior (`docs/archive/deferred.md`, 2026-12-03). The task record forbids a mock
  or sample change, so `SQL_C_BINARY -> SQL_BINARY`/`SQL_VARBINARY`/
  `SQL_LONGVARBINARY` success is covered by a host unit test in
  `sdk/src/odbc/convert/parameter.rs` (same byte value); the direct SDK test
  covers the character and fixed-target binary rows, which send a `text`,
  `integer`, `bit`, `date`, `time`, or `timestamp` value.
- **ODBC 2.x C identifiers are input-only in this slice (output aliasing
  landed separately).**
  `SQL_C_DATE`/`SQL_C_TIME`/`SQL_C_TIMESTAMP` (9/10/11) bind through the shared
  `is_known_c_type` with this slice, so the input conversion accepts them. The
  SQL-to-C output path (`sdk/src/odbc/convert/to_c.rs` and `temporal.rs`, used by
  `SQLBindCol`/`SQLGetData`/output write-back) matches only 91/92/93 in this
  slice; the SQL-to-C output slice aliases 9/10/11 to 91/92/93 with the same
  conversion rows (see
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md`). No output scenario in
  this slice uses the 2.x identifiers.
- **Cross-implementation parameter gap.** The dated `docs/archive/deferred.md` entry
  "No cross-implementation scenario binds a parameter — open" is addressed by
  this fixture and the `--parameters` tier; the architect closes it with the
  implementation. No reference conflict exists: the cases use only the
  `SQL_C_CHAR` -> `SQL_INTEGER` conversion and the inert
  ColumnSize/DecimalDigits values the digest defines.
- **`ParameterNumber` above the host cap is host-defined.** The reference fixes
  no maximum *ParameterNumber* and its `07009` row (marked (DM)) names only a
  value below 1, so a number above `SQLSMALLINT::MAX` has no defined state. The
  host caps at the APD/IPD `SQL_DESC_COUNT` width and reports `07009` (the
  function's invalid-descriptor-index state, already used for the number gate),
  leaves both counts unchanged, and never grows the record list. This is a host
  cap, not a capture deviation; see "Host rule: ParameterNumber host cap".
- **`SQL_ATTR_PARAMSET_SIZE` oversized value is `HY024`, not `01S02`.** The
  reference's `SQLSetStmtAttr` `01S02` row names `SQL_ATTR_ROW_ARRAY_SIZE`
  (and other attributes) for a substituted value; the repo's existing
  `SQL_ATTR_ROW_ARRAY_SIZE` cap is `HY024` (recorded at
  `docs/archive/deferred/archive/2026-12.md:1049-1065`). The ADR follows the repo
  convention: `SQL_ATTR_PARAMSET_SIZE` accepts `1..=65535`, rejects 0 and
  larger with `HY024` leaving the stored value unchanged; the descriptor
  `SQL_DESC_ARRAY_SIZE` keeps its 0-allowed behavior. This is a documented
  deviation from the reference's `01S02` substitution for an oversized rowset
  size.
- **`SQL_DESC_ROWS_PROCESSED_PTR` width table/prose contradiction.** The
  `SQLSetDescField` header table types `SQL_DESC_ROWS_PROCESSED_PTR` as
  `SQLULEN *` for both IRD and IPD, while its prose says "In an IPD, this
  SQLUINTEGER * header field points to a buffer containing the number of sets
  of parameters that have been processed, including error sets" (4 bytes). The
  host stores a width tag in the IPD header (`rows_processed_width`):
  `SQLULEN` when set through `SQL_ATTR_PARAMS_PROCESSED_PTR`, `SQLUINTEGER`
  when set through `SQLSetDescField(SQL_DESC_ROWS_PROCESSED_PTR)` on the IPD,
  and writes that width at execute. The IRD `SQL_DESC_ROWS_PROCESSED_PTR`
  (`SQLULEN *`) is unchanged. The reference is contradictory; the host follows
  the prose for the IPD descriptor path and the statement-attribute type for
  the attribute path.
- **`SQL_ROW_SUCCESS_WITH_INFO` numeric collision.** The SDK values are
  `SQL_ROW_SUCCESS` 0, `SQL_ROW_DELETED` 1, `SQL_ROW_UPDATED` 2,
  `SQL_ROW_ADDED` 4, `SQL_ROW_ERROR` 5, `SQL_ROW_SUCCESS_WITH_INFO` 6;
  `SQL_PARAM_PROCEED` 0, `SQL_PARAM_IGNORE` 1. `SQL_ROW_DELETED` = 1 collides
  with `SQL_PARAM_IGNORE` and `SQL_ROW_SUCCESS` = 0 collides with
  `SQL_PARAM_PROCEED`; both values in each pair mean the same thing, so the
  collision is harmless. The reference's `SQLBindParameter` "Ignoring a Set of
  Parameters" section defines the row-status mapping; the `SQLSetStmtAttr`
  page names only `SQL_PARAM_PROCEED`/`SQL_PARAM_IGNORE`. The host accepts the
  row-status values as the reference defines.
- **Deferred entry closure is owned by lane 2's
  `close-deferred-entries-lane1`.** `DEF-2026-12-17-parameter-arrays-are-single-row-an-apd-a`
  is closed by lane 2's `close-deferred-entries-lane1` after this ADR lands;
  this task does not edit `docs/archive/deferred/open.md` or
  `docs/archive/deferred/archive/2026-12.md`.
- **No SQL Server capture; the reference decides.** Parameter arrays are not
  captured: the tests are direct SDK conformance tests against the mock, and
  the reference decides behavior and SQLSTATEs. The mock is the backend; its
  deterministic multi-row modeling is a sidecar convention, not a SQL Server
  parity requirement. No `ScenarioDefinition`, `REQUIRED_SCENARIOS` entry,
  baseline change, golden-list entry, or `PENDING_REPLAY` entry is added.
- **The interim Slice 1 `HYC00` gate for data-at-execution/output-capable
  arrays is not final behavior.** The ADR's Slice 1 gates data-at-execution
  arrays and output-capable arrays with `HYC00` before any request until
  Slice 3; the task implements Slice 3, so the final behavior is the full array
  path with per-set output write-back and data-at-execution. The spec pins the
  final behavior; the coder may land the interim gate in Slice 1 and remove it
  in Slice 3, but the final tests expect the Slice 3 behavior.
- **`SQLGetInfo` `SQL_PARAM_ARRAY_ROW_COUNTS`/`SQL_PARAM_ARRAY_SELECTS` are
  host-local and capability-gated.** The reference's fallback default is 0L;
  the host reports `SQL_PARC_BATCH` (1) and `SQL_PAS_BATCH` (1) when the
  sidecar advertises `supports_parameter_arrays`, and 0 otherwise. The values
  are connection-scoped (`08003` before connect or after disconnect). The
  phase-4 `sql-get-info.md` spec lists these InfoTypes as plain UINTEGER; this
  slice adds the capability-gated values.
