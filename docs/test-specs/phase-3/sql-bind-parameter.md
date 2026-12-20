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
input-conversion matrix", with the deferred pairs named there. A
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
  slice defers: `SQL_C_NUMERIC`, `SQL_C_GUID` (its six character targets and
  `SQL_GUID`), the interval C/SQL types, character-to-binary,
  character-to-interval, and exact-numeric-to-single-field-interval. `HYC00`
  must not stand in for `07006`; a deferred C source still answers `07006` for a
  target outside its table. Data-at-execution is an input mode, not a deferred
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
  numeric target (`07006`); every defined interval-source pair is deferred to
  `HYC00` in this slice.

### Implemented versus deferred pairs mapped to the current host state

The shipped input-conversion slice (`sdk/src/odbc/convert/parameter.rs`) runs
the family check first: an undefined pair is `07006`, and `HYC00` applies only
to a defined pair the slice defers.

Implemented pairs:

- character sources (`SQL_C_CHAR`/`SQL_C_WCHAR`) to the character, exact
  numeric, approximate numeric, bit, date, time, and timestamp targets (the
  exact-numeric and timestamp rows resolve as in "Resolved input-conversion
  rules");
- approximate (`SQL_C_FLOAT`/`SQL_C_DOUBLE`) to exact numeric;
- binary (`SQL_C_BINARY`) to the binary, character, fixed numeric, bit, date,
  time, and timestamp targets;
- temporal structures (`SQL_C_TYPE_DATE`/`SQL_C_TYPE_TIME`/
  `SQL_C_TYPE_TIMESTAMP`, and the ODBC 2.x C identifiers `SQL_C_DATE`/
  `SQL_C_TIME`/`SQL_C_TIMESTAMP`, which map by argument position) to the
  date/time/timestamp and character targets.

The ODBC 2.x temporal C identifiers are already accepted by the production
path: the `3-sql-bind-parameter-input-conversion` dependency landed
`is_known_c_type` (9/10/11), `c_type_size` (6/6/16), and the `source_family`
mapping in `sdk/src/odbc/convert/`, and the FFI gate uses `is_known_c_type`, so
`SQLBindParameter` accepts them today. This fixture freezes that acceptance;
the coder adds only the regression tests named under "Frozen-matrix conformance
cases" and no behavior change is expected.

Deferred to `HYC00` (defined pairs this slice does not implement):

- every defined `SQL_C_NUMERIC` pair;
- every defined `SQL_C_GUID` pair: the six character targets and `SQL_GUID`;
- every defined interval C-source pair: the character targets, the exact
  numeric targets for a single-field interval, and the interval targets;
- character sources to the binary and interval SQL targets;
- exact numeric sources to the single-field interval SQL targets.

Every undefined pair is `07006`, never `HYC00`, including for a deferred C
source: a GUID target outside the six character types and `SQL_GUID`
(`SQL_C_GUID -> SQL_INTEGER`), `SQL_C_NUMERIC -> SQL_TYPE_DATE`, an exact
numeric source to a multi-field interval SQL target (`SQL_C_LONG ->
SQL_INTERVAL_DAY_TO_SECOND`), and an interval C source to an approximate target
or, when the C interval is multi-field, to an exact numeric target
(`SQL_C_INTERVAL_DAY_TO_SECOND -> SQL_REAL`/`SQL_INTEGER`).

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
- `bind_parameter_deferred_sources_are_hyc00`,
  `bind_parameter_guid_defined_targets_are_hyc00`,
  `bind_parameter_deferred_sources_still_reject_undefined_targets`,
  `bind_parameter_data_at_execution_is_input_in_parts`, and
  `bind_parameter_data_at_execution_pair_check_precedes_the_deferred_c_type`
  (deferred/undefined precedence and data-at-execution).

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
| `bind_parameter_input_character_binary_deferred` | `SQL_C_CHAR` | `SQL_BINARY` | 4 / 0 | `"01FF"` | `SQL_ERROR` / `HYC00` | host-local (SDK) |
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
| `bind_parameter_input_numeric_decimal_deferred` | `SQL_C_NUMERIC` | `SQL_DECIMAL` | 6 / 2 | 12.34 | `SQL_ERROR` / `HYC00` | host-local (SDK) |
| `bind_parameter_input_guid_character_deferred` | `SQL_C_GUID` | `SQL_CHAR` | 36 / 0 | a GUID | `SQL_ERROR` / `HYC00` | host-local (SDK) |
| `bind_parameter_input_guid_varchar_deferred` | `SQL_C_GUID` | `SQL_VARCHAR` | 36 / 0 | a GUID | `SQL_ERROR` / `HYC00` | host-local (SDK) |
| `bind_parameter_input_guid_guid_deferred` | `SQL_C_GUID` | `SQL_GUID` | 16 / 0 | a GUID | `SQL_ERROR` / `HYC00` | host-local (SDK) |
| `bind_parameter_input_numeric_date_undefined` | `SQL_C_NUMERIC` | `SQL_TYPE_DATE` | 10 / 0 | 12.34 | `SQL_ERROR` / `07006` | host-local (SDK) |
| `bind_parameter_input_guid_integer_undefined` | `SQL_C_GUID` | `SQL_INTEGER` | 10 / 0 | a GUID | `SQL_ERROR` / `07006` | host-local (SDK) |
| `bind_parameter_input_data_at_execution_deferred` | `SQL_C_CHAR` | `SQL_VARCHAR` | 20 / 0 | indicator `SQL_DATA_AT_EXEC` | `SQL_NEED_DATA` (input in parts; then `SQLParamData`/`SQLPutData`) | host-local (SDK) |
| `bind_parameter_input_data_at_execution_undefined_pair` | `SQL_C_NUMERIC` | `SQL_TYPE_DATE` | 10 / 0 | indicator `SQL_DATA_AT_EXEC`, then a 19-byte `SQL_NUMERIC_STRUCT` | `SQL_ERROR` / `07006` at the final `SQLParamData`, no frame | host-local (SDK) |

`SQLNumParams` is host-local and counts the `?` parameter markers in the text a
successful prepare stored, skipping string literals, quoted and bracketed
identifiers, and `--`/`/* */` comments; bindings do not change the count.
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
and bracketed identifiers, and `--`/`/* */` comments are skipped, so a `?`
inside them is literal text) and substitute bound parameter values.

The SQL Server capture in `docs/test-specs/phase-0/sql-prepare.md` confirms the
marker rules the host, mock, and samples implement: `SQLNumParams` reports 1
for `customer_id = ?`, 3 for three markers, and 0 when the only `?` is inside a
string literal, a double-quoted or bracketed identifier, a `--` line comment, or
a `/* */` block comment; `SQLDescribeParam` returns `07009` past the markers; a
direct execute of a marker with nothing bound is `07002`; and a following
`SQLNumParams` is `HY010` (the reference's "only after `SQLPrepare`" rule, which
the Driver Manager screens).

## Output and input/output parameter write-back (this slice)

This slice implements `SQL_PARAM_OUTPUT` and `SQL_PARAM_INPUT_OUTPUT`. The
streamed kinds (`SQL_PARAM_INPUT_OUTPUT_STREAM`, `SQL_PARAM_OUTPUT_STREAM`)
were initially `HYC00` at bind; the later `streamed-parameter-kinds` slice
(see `docs/test-specs/phase-3/sql-bind-parameter-streamed-kinds.md`) accepts
both at bind, enforces the reference's execute-time `07007` rule for kind 8,
and returns `HYC00` at execute for the unimplemented streaming slice. The
`SQL_PARAM_DATA_AVAILABLE` state machine, `SQLGetData` on parameters, the
`SQLParamData` token, and `SQLMoreResults` for streamed output stay out of
scope. Input-only behavior must not change.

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
- A statement with an output-capable binding (`SQL_PARAM_OUTPUT` or
  `SQL_PARAM_INPUT_OUTPUT`) against a sidecar that did **not** advertise
  `HelloResponse.supports_output_parameters` is `SQL_ERROR`/`HYC00` at
  `SQLExecute`/`SQLExecDirect`, checked **before any execute frame**. Input-only
  statements never perform this check.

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
  `PENDING_REPLAY` (recorded in `docs/deferred.md`).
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
- Conversion SQLSTATEs match `SQLGetData`: a known-but-deferred C target is
  `HYC00`, a pair with no defined conversion is `07006`, whole-digit loss is
  `22003`, fractional truncation is `01S07`, and right truncation is `01004`.
  The execute return is `SQL_ERROR` for the error states and
  `SQL_SUCCESS_WITH_INFO` for `01004`/`01S07`; the reply's result and page are
  still installed for a warning.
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
  marker-count check, and a mismatch is `07002`.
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
| `streamed_parameter_with_an_allowed_indicator_is_hyc00_at_execute` | host-local | Kind 8 with `SQL_NULL_DATA`, `SQL_DEFAULT_PARAM`, `SQL_DATA_AT_EXEC`, or `SQL_LEN_DATA_AT_EXEC(len)`, and kind 16 with any indicator (including both pointers null), are `SQL_ERROR`/`HYC00` at `SQLExecute` with no frame. |
| `streamed_parameter_with_an_allowed_indicator_is_hyc00_at_exec_direct` | host-local | Kind 8 with `SQL_DATA_AT_EXEC` is `SQL_ERROR`/`HYC00` (not `SQL_NEED_DATA`) at `SQLExecDirect` with no frame. |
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
| `the_mock_rejects_a_marker_count_mismatch` | mock sidecar | One binding for two markers, and no bindings after `SQL_RESET_PARAMS`, are the mock's `07002`. |
| `exec_direct_writes_back_a_character_output_parameter` | mock sidecar | A character `SQL_PARAM_OUTPUT` binding receives `output-1` and the indicator is its untruncated byte length (8). |
| `output_parameter_null_writes_sql_null_data_and_leaves_the_buffer_untouched` | mock sidecar | The `OUTPUT_NULL` convention returns a NULL cell: the indicator is `SQL_NULL_DATA` and the data buffer keeps its sentinel. |
| `output_parameter_null_with_a_null_indicator_is_22002` | mock sidecar | An `SQL_PARAM_OUTPUT` binding with a non-null value buffer and a null `StrLen_or_IndPtr` receives a NULL cell (`OUTPUT_NULL`): `SQL_ERROR`/`22002`, buffer untouched. |
| `input_output_parameter_null_with_a_null_indicator_is_22002` | mock sidecar | The same for `SQL_PARAM_INPUT_OUTPUT` after input substitution: `SQL_ERROR`/`22002`, buffer untouched. |
| `output_parameter_absent_record_with_a_null_indicator_is_22002` | mock sidecar | An `SQL_PARAM_OUTPUT` binding whose record the sidecar omits (an unmodeled SQL type) with a null `StrLen_or_IndPtr`: `SQL_ERROR`/`22002`, buffer untouched. |
| `output_parameter_value_with_a_null_indicator_writes_the_value` | mock sidecar | A non-NULL returned value with a null `StrLen_or_IndPtr` still writes `output-1` and succeeds (green now and after; the guard against an over-broad `22002`). |
| `output_character_truncation_is_01004_with_the_untruncated_indicator` | mock sidecar | A four-byte character buffer truncates `output-1` to three characters plus NUL, warns `01004`, and reports 8 in the indicator. |
| `output_parameter_conversion_failure_reports_the_conversion_sqlstate` | mock sidecar | A known-but-deferred C target (`SQL_C_NUMERIC`) binds and the write-back is `HYC00`. |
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
| `bind_parameter_streamed_output_kinds` | flex / portable | `SQL_ERROR` / `HY105` (DM) for both streamed kinds; the host binds (`SQL_SUCCESS`) and returns `HYC00` at execute after the `07007` check | `PENDING_REPLAY` |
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
| `bind_parameter_execute_date` | flex / portable | `SQL_ERROR` / `HYC00` at bind for `SQL_C_TYPE_DATE` → `SQL_TYPE_DATE` (SQLSRV32 limitation); the capture stops there | `PENDING_REPLAY` (capture deviation) |
| `bind_parameter_execute_time` | flex / portable | `SQL_ERROR` / `HYC00` at bind for `SQL_C_TYPE_TIME` → `SQL_TYPE_TIME` (SQLSRV32 limitation); the capture stops there | `PENDING_REPLAY` (capture deviation) |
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
| `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT, SQL_C_DEFAULT` / `SQL_C_BINARY` / `SQL_C_NUMERIC`, `SQL_VARCHAR` / `SQL_VARBINARY` / `SQL_NUMERIC`, ...)` | `SQL_SUCCESS` | — | known-but-deferred C targets bind; the conversion at execute is `HYC00` or implemented |
| `SQLBindParameter(stmt, 3, ...)` then parameter 1, or binding parameter 1 twice | `SQL_SUCCESS` | — | the APD `SQL_DESC_COUNT` grows to the highest number and a rebind replaces the earlier binding |
| `SQLBindParameter(stmt, 1, SQL_PARAM_OUTPUT` / `SQL_PARAM_INPUT_OUTPUT`, ...)` | `SQL_SUCCESS` | — | output/input-output bind is host-local; the capture's SQLSRV32 agrees |
| `SQLBindParameter(stmt, 1, SQL_PARAM_OUTPUT, ..., ParameterValuePtr = null, StrLen_or_IndPtr = null)` | `SQL_SUCCESS` | — | both null discards the output value |
| `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT_OUTPUT_STREAM` / `SQL_PARAM_OUTPUT_STREAM`, ...)` | `SQL_SUCCESS` | — | host: the reference defines the kinds; `SQL_DESC_PARAMETER_TYPE` reports 8/16 on the IPD and APD (the capture's DM returns `HY105`) |
| `SQLBindParameter(stmt, 1, SQL_PARAM_OUTPUT_STREAM, ..., ParameterValuePtr = null, StrLen_or_IndPtr = null)` | `SQL_SUCCESS` | — | both null discards the output value |
| `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT_OUTPUT_STREAM, ..., ParameterValuePtr = null, StrLen_or_IndPtr = null)` | `SQL_ERROR` | `HY009` | kind 8 is not `SQL_PARAM_OUTPUT` |
| execute with a kind-8 binding whose indicator is an ordinary length, `SQL_NTS`, or null | `SQL_ERROR` | `07007` | an input bound buffer is not allowed for `SQL_PARAM_INPUT_OUTPUT_STREAM`; checked before any frame |
| execute with a kind-8 binding whose indicator is `SQL_NULL_DATA`, `SQL_DEFAULT_PARAM`, `SQL_DATA_AT_EXEC`, or `SQL_LEN_DATA_AT_EXEC(len)` | `SQL_ERROR` | `HYC00` | the streaming slice is not implemented; checked before any frame and before the data-at-execution path |
| execute with a kind-16 binding (any indicator, including both pointers null) | `SQL_ERROR` | `HYC00` | the streaming slice is not implemented; kind 16 ignores its indicator at input and is not `07007` |
| execute with a character `SQL_PARAM_OUTPUT` binding | `SQL_SUCCESS`, buffer `output-1`, indicator 8 | — | write-back through the SQL-to-C matrix |
| execute with a NULL output record | `SQL_SUCCESS`, indicator `SQL_NULL_DATA`, buffer untouched | — | absent/NULL output |
| execute with a short character output buffer | `SQL_SUCCESS_WITH_INFO`, truncated text, indicator = untruncated length | `01004` | right truncation |
| execute with a deferred output C target (`SQL_C_NUMERIC`) | `SQL_ERROR` | `HYC00` | conversion matches SQLGetData |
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
| `SQLExecDirect`/`SQLExecute` with fewer bindings than markers | `SQL_ERROR` | `07002` | before the round trip |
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
| `bind_parameter_output_kind` | flex / portable | golden; replays green once the host binds `SQL_PARAM_OUTPUT` |
| `bind_parameter_input_output_kind` | flex / portable | golden; replays green once the host binds `SQL_PARAM_INPUT_OUTPUT` |
| `bind_parameter_streamed_output_kinds` | flex / portable | `PENDING_REPLAY`: DM `HY105` at bind, host `SQL_SUCCESS` at bind and `HYC00` at execute after the `07007` check; the streaming slice remains unimplemented |
| `bind_parameter_null_indicator` | flex / portable | green in the golden set |
| `bind_parameter_null_value_ordinary_indicator` | flex / portable | `PENDING_REPLAY`: capture binds, host `HY009` |
| `bind_parameter_negative_decimal_digits_ignored` | flex / portable | golden; replays green once validation is scoped to the mapped types (coder removes the `PENDING_REPLAY` entry) |
| `bind_parameter_column_size_ignored_for_integer` | flex / portable | golden; replays green once validation is scoped to the mapped types (coder removes the `PENDING_REPLAY` entry) |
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
| `bind_parameter_execute_character_varchar` | flex / portable | golden; replays green once the mock and the Java sample model the `name = ?` predicate (coder removes the `PENDING_REPLAY` entry) |
| `bind_parameter_execute_timestamp` | flex / portable | golden; replays green once the mock and the Java sample model the `created_at = ?` predicate (coder removes the `PENDING_REPLAY` entry) |
| `bind_parameter_execute_date_to_timestamp` | flex / portable | golden; replays green once the mock and the Java sample model the date-cast predicate (coder removes the `PENDING_REPLAY` entry) |
| `bind_parameter_execute_date` | flex / portable | `PENDING_REPLAY`: SQLSRV32 `HYC00` at bind, host `SQL_SUCCESS` (capture deviation) |
| `bind_parameter_execute_time` | flex / portable | `PENDING_REPLAY`: SQLSRV32 `HYC00` at bind, host `SQL_SUCCESS` (capture deviation) |
| `bind_parameter_execute_input_output_value` | flex / portable | golden; replays green once the mock and the Java sample model the `{call}` echo procedure (coder removes the `PENDING_REPLAY` entry) |
| `bind_parameter_execute_output_value` | flex / portable | golden; replays green once the mock and the Java sample model the `{call}` echo procedure (coder removes the `PENDING_REPLAY` entry) |

- **Streamed parameter kinds (2026-12-20, task `streamed-parameter-kinds`).**
  No new capture, `ScenarioDefinition`, `REQUIRED_SCENARIOS` entry, baseline
  change, golden-list entry, or `PENDING_REPLAY` entry. The existing
  `bind_parameter_streamed_output_kinds` stays `PENDING_REPLAY` with the
  updated reason (the legacy DM returns `HY105` at bind; the host binds
  `SQL_SUCCESS` and returns `HYC00` at execute after the `07007` check). The
  five new host-local tests listed under "Scenarios" are the red-first
  contract for bind acceptance, the `SQL_DESC_PARAMETER_TYPE` read-back, the
  execute-time `07007` rule for kind 8, and the execute-time `HYC00` boundary;
  see `docs/test-specs/phase-3/sql-bind-parameter-streamed-kinds.md`.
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
  limitation (`docs/deferred.md`), not a host expectation.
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
  set; `bind_parameter_streamed_output_kinds` stays pending with the DM `HY105`
  versus host `HYC00` reason (the later `streamed-parameter-kinds` slice keeps
  it pending with the updated bind-acceptance reason; see
  `docs/test-specs/phase-3/sql-bind-parameter-streamed-kinds.md`).
  `REQUIRED_SCENARIOS` and both baseline files are
  unchanged. The direct SDK tests listed under "Scenarios" are the red-first
  contract: on the current tree they fail because the host still reports
  `HYC00` at bind, the mock does not advertise or return output parameters, and
  no write-back exists. They must pass once the proto fields, capability
  negotiation, host write-back, and the mock convention land.
- **Output NULL with a null indicator is `22002` (red-first revision,
  2026-12-15).** The three direct SDK tests
  `output_parameter_null_with_a_null_indicator_is_22002`,
  `input_output_parameter_null_with_a_null_indicator_is_22002`, and
  `output_parameter_absent_record_with_a_null_indicator_is_22002` are the
  red-first contract for the corrected write-back rule: on the current tree each
  fails because the host returns `SQL_SUCCESS` when there is no indicator to
  write; they must pass once the `22002` rule lands.
  `output_parameter_value_with_a_null_indicator_writes_the_value` is green on
  the current tree and must stay green (the rule is only for NULL data). The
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
  They are the red-first contract for this slice: on the current tree each one
  fails at its first assertion because a successful `SQLExecDirect` is still
  `HY010`; they must pass once the direct execution state is retained, while
  the prepared-statement describe tests stay green.
- `DriverApi` surface: the harness gains free functions `bind_parameter`,
  `num_params`, and `describe_param`; the ABI tier resolves the three exports by
  name in `bind_parameter_through_the_dll`. The conversion tests reuse the
  existing `bind_parameter`, `prepare`, `exec_direct`, and `execute` wrappers.
  The output tests need no new wrapper: `bind_parameter` already carries
  `input_output_type` and nullable value/indicator pointers, and the write-back
  is observed through the caller's buffer and indicator.
- Replay test location and scenario filter: the conversions are the direct
  conformance file `test-harness/tests/statement_parameter_conversions.rs`; no
  replay filter applies. The shipped conversion cases are green; the round-2
  corrections listed below are red-first until the coder changes the pair
  classification.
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
  green on the current tree. The round-2 reference corrections add four
  red-first tests: `bind_parameter_guid_defined_targets_are_hyc00`,
  `bind_parameter_exact_numeric_to_multi_field_interval_is_undefined`,
  `bind_parameter_interval_sources_reject_approximate_and_multi_field_exact_targets`,
  and `bind_parameter_data_at_execution_pair_check_precedes_the_deferred_c_type`.
  They fail until the pair classification changes (GUID character targets and
  `SQL_GUID` are defined-but-deferred; an exact numeric source to a multi-field
  interval is `07006`; an interval source to an approximate or multi-field
  exact target is `07006`; and the DAE pair check runs before the deferred-C-type
  decode). The timestamp-literal-to-`SQL_TYPE_TIME` `22008` boundary added to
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
  golden-list entry, and no `PENDING_REPLAY` entry. The red-first contract is
  the three direct SDK tests in `test-harness/tests/statement_descriptor.rs`:
  `bind_parameter_apd_reports_datetime_descriptor_fields`,
  `bind_col_ard_reports_datetime_descriptor_fields`, and
  `bind_parameter_ipd_reports_datetime_descriptor_fields`. On the current tree
  each fails at its first assertion because `SQL_DESC_TYPE` reports the concise
  type (91/92/93 or 9/10/11) instead of `SQL_DATETIME` (9), and
  `SQL_DESC_DATETIME_INTERVAL_CODE` is `HY091` on the field path and 0 on the
  record path for the 2.x identifiers; they must pass once
  `ColumnFamily::of`, `derived_datetime_interval_code`, and
  `descriptor_numeric` in `sdk/src/odbc/descriptor/` recognize both identifier
  families. The coder extends the unit tests in
  `sdk/src/odbc/ffi/statement/mod.rs` and adds the ABI/unit coverage in the
  implementation commit, and closes the deferred entry there. The reference
  decides every field; the capture is silent on descriptor fields.
- **`ParameterNumber` host cap (memory-audit M3).** The bind rejects a number
  above `SQLSMALLINT::MAX` (32767) with `SQL_ERROR`/`07009` instead of growing
  the APD/IPD record lists to the application's index. It is a host cap, not a
  capture deviation (a capture cannot exercise a 65535-parameter bind and the
  reference is silent above the `SQL_DESC_COUNT` range). The red-first contract
  is the unit
  `descriptor.rs::bind_parameter_rejects_a_parameter_number_above_the_host_cap`
  and the SDK test
  `bind_parameter_rejects_a_parameter_number_above_the_host_cap` in
  `test-harness/tests/statement_bind_parameter.rs`; both land in the
  implementation commit. No `ScenarioDefinition`, `REQUIRED_SCENARIOS` entry,
  baseline change, mock change, golden-list entry, or `PENDING_REPLAY` entry is
  added.
- Assertions: direct return codes and `SQLSTATE`s; a successful conversion
  reaches the mock (a non-empty page, or the looked-up row for a scale-zero
  decimal), and a rejected conversion leaves the mock report file unchanged.
  The describe tests read the mock's deterministic per-parameter records. The
  output tests read the caller's buffer and indicator after the execute, assert
  the mock's deterministic `output-<n>`/`40 + n` values, and compare the report
  file to prove the capability rejection and the failed-reply path sent no
  write-back-producing frame.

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
  capture deviation. Recorded in `docs/deferred.md`.
- **SQLSRV32 rejects the date/time SQL parameter targets.** The captured
  `SQLBindParameter(SQL_C_TYPE_DATE → SQL_TYPE_DATE)` and
  `(SQL_C_TYPE_TIME → SQL_TYPE_TIME)` return `SQL_ERROR`/`HYC00` ("optional
  feature not implemented"); the ODBC 2.x `SQL_DATE`/`SQL_TIME` spellings are
  rejected the same way, and only `SQL_TYPE_TIMESTAMP` binds. The
  SQLBindParameter reference's `HYC00` covers a valid ODBC SQL type the data
  source does not support, so the rejection is SQLSRV32's limitation; the host
  implements both pairs. The scenarios stop at the failed
  bind and are `PENDING_REPLAY`; `docs/deferred.md` records the limitation.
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
  removed, and the `docs/deferred.md` entry is retired. The remaining
  host-defined deviation is a null value pointer with an ordinary indicator
  (`bind_parameter_null_value_ordinary_indicator`), which stays
  `PENDING_REPLAY`. A `docs/agent-changes/` proposal carries the updated
  `.claude/rules/odbc-behavior.md` `SQLBindParameter` bullet.
- **Output parameters are implemented; the streamed kinds bind and return
  `HYC00` at execute (revised 2026-12-20).** This slice makes
  `SQL_PARAM_OUTPUT` and `SQL_PARAM_INPUT_OUTPUT` bind and write the returned
  value back through the SQLGetData SQL-to-C matrix, so
  `bind_parameter_output_kind` and `bind_parameter_input_output_kind` move to
  the golden set. The reference defines the streamed kinds, and the later
  `streamed-parameter-kinds` slice accepts `SQL_PARAM_INPUT_OUTPUT_STREAM` and
  `SQL_PARAM_OUTPUT_STREAM` at bind, enforces the execute-time `07007` rule for
  kind 8, and returns `HYC00` at execute for the unimplemented streaming slice
  (see `docs/test-specs/phase-3/sql-bind-parameter-streamed-kinds.md`). The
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
  existing SQLGetData matrix: a deferred C target is `HYC00`, no defined
  conversion is `07006`, whole-digit loss is `22003`, fractional truncation is
  `01S07`, and right truncation is `01004`. `22002` (NULL output with a null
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
  the architect retires the matching `docs/deferred.md` entry.
- **Driver-Manager-screened SQLSTATEs.** `07009`, `HY009`, and `HY105` are marked
  "(DM)" in the reference. The Driver Manager screens them before the driver for
  DM callers; the host also enforces them directly so direct-FFI callers see the
  same answer, as with the existing `HY095` `SQLGetFunctions` path. The capture
  records the DM's answers: `07009` for parameter number 0, `HY105` for an
  invalid kind (the legacy DM also returns `HY105` for the streamed kinds,
  which the reference defines; the host accepts them at bind and returns
  `HYC00` at execute after the `07007` check), and `HY009` for both-null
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
  `SQL_WLONGVARCHAR` and to `SQL_GUID` are defined pairs. This slice defers
  every defined GUID pair, so each is `HYC00`; only a target outside the table
  is `07006`.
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
- **Remaining deferred conversions.** Date/time SQL targets (`SQL_TYPE_DATE`,
  `SQL_TYPE_TIME`, and the ODBC 2.x concise forms), binary values, and
  approximate-to-decimal are still `HYC00` in the host. This spec-only slice
  freezes their reference contract under "Frozen C-to-SQL input-conversion
  matrix"; the follow-up implementation slice implements the date/time,
  approximate-to-decimal, and binary rows, while `SQL_C_NUMERIC`, `SQL_C_GUID`,
  and interval types stay `HYC00` and every undefined pair is `07006`. The dated
  `docs/deferred.md` entry for the conversion subset is addressed by the
  follow-up implementation.
- **Data-at-execution is implemented, not `HYC00` (frozen-row correction,
  2026-12-15).** `SQLParamData` and `SQLPutData` were exported and the
  data-at-execution input path landed in `feat/param-data-put-data`
  (`docs/deferred.md`, 2026-12-12): an `SQL_PARAM_INPUT` binding with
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
  that behavior (`docs/deferred.md`, 2026-12-03). The task record forbids a mock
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
- **Cross-implementation parameter gap.** The dated `docs/deferred.md` entry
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
