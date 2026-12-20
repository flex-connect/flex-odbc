# SQLBindParameter: the ODBC 3.8 streamed parameter kinds (Phase 3)

This spec freezes the partial `SQLBindParameter` contract for the two ODBC 3.8
streamed parameter kinds, `SQL_PARAM_INPUT_OUTPUT_STREAM` (8) and
`SQL_PARAM_OUTPUT_STREAM` (16), and the execute-time rules that follow from
them. It was revised on 2026-12-20 (task `streamed-parameter-kinds`) to
supersede the earlier fixture that froze `HYC00` at bind: the host now accepts
both kinds at bind, enforces the reference's execute-time `07007` rule for
kind 8, and returns `HYC00` at execute for the unimplemented streaming slice.

The full streaming surface — the `SQL_PARAM_DATA_AVAILABLE` state machine,
`SQLGetData` on parameters, the `SQLParamData` token, `SQLMoreResults` for
streamed output, and deferred bound output write-back — is deferred (see
`docs/deferred/open.md`, `DEF-2026-12-02-output-parameters-and-data-at-execution`).
This fixture lands the bind acceptance and the execute-time `07007`/`HYC00`
boundary only.

There is no new SQL Server capture and none is possible: the capture tool's
legacy Driver Manager rejects the streamed kinds with `HY105` before the driver
sees the call, so the Microsoft reference is the sole oracle for the host
contract and the one existing capture records the deviation.

## Reference

- SQLBindParameter (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17
- SQLExecute (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecute-function?view=sql-server-ver17
- SQLExecDirect (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17
- Retrieving Output Parameters Using SQLGetData (develop-app, SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/retrieving-output-parameters-using-sqlgetdata?view=sql-server-ver17
- SQLParamData (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlparamdata-function?view=sql-server-ver17
- SQLPutData (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlputdata-function?view=sql-server-ver17
- SQLGetData (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
- Phase-3 parent spec this document extends:
  `docs/test-specs/phase-3/sql-bind-parameter.md`.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### SQLBindParameter — Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLBindParameter — SQLSTATE

"When **SQLBindParameter** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values typically returned by
**SQLBindParameter** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL\_ERROR,
unless noted otherwise."

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07006 | Restricted data type attribute violation | The data type identified by the *ValueType* argument cannot be converted to the data type identified by the *ParameterType* argument. Notice that this error may be returned by **SQLExecDirect**, **SQLExecute**, or **SQLPutData** at execution time, instead of by **SQLBindParameter**. |
| 07009 | Invalid descriptor index | (DM) The value specified for the argument *ParameterNumber* was less than 1. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the \*\*MessageText\* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY003 | Invalid application buffer type | The value specified by the argument *ValueType* was not a valid C data type or SQL\_C\_DEFAULT. |
| HY004 | Invalid SQL data type | The value specified for the argument *ParameterType* was neither a valid ODBC SQL data type identifier nor a driver-specific SQL data type identifier supported by the driver. |
| HY009 | Invalid argument value | (DM) The argument *ParameterValuePtr* was a null pointer, the argument *StrLen\_or\_IndPtr* was a null pointer, and the argument *InputOutputType* was not SQL\_PARAM\_OUTPUT. (DM) SQL\_PARAM\_OUTPUT, where the argument *ParameterValuePtr* was a null pointer, the C type was char or binary, and the BufferLength (*cbValueMax*) was greater than 0. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when **SQLBindParameter** was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY021 | Inconsistent descriptor information | The descriptor information checked during a consistency check was not consistent. (See the "Consistency Checks" section in **SQLSetDescField**.) The value specified for the argument *DecimalDigits* was outside the range of values supported by the data source for a column of the SQL data type specified by the *ParameterType* argument. |
| HY090 | Invalid string or buffer length | (DM) The value in *BufferLength* was less than 0. (See the description of the SQL\_DESC\_DATA\_PTR field in **SQLSetDescField**.) |
| HY104 | Invalid precision or scale value | The value specified for the argument *ColumnSize* or *DecimalDigits* was outside the range of values supported by the data source for a column of the SQL data type specified by the *ParameterType* argument. |
| HY105 | Invalid parameter type | (DM) The value specified for the argument *InputOutputType* was invalid. (See "Comments.") |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the value specified for the argument *ValueType* and the driver-specific value specified for the argument *ParameterType*. The value specified for the argument *ParameterType* was a valid ODBC SQL data type identifier for the version of ODBC supported by the driver but was not supported by the driver or data source. The driver supports only ODBC 2.*x* and the argument *ValueType* was one of the following: SQL\_C\_NUMERIC SQL\_C\_SBIGINT SQL\_C\_UBIGINT and all the interval C data types listed in [C Data Types](../appendixes/c-data-types) in Appendix D: Data Types. The driver only supports ODBC versions prior to 3.50, and the argument *ValueType* was SQL\_C\_GUID. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

### SQLBindParameter — InputOutputType argument

"The *InputOutputType* argument specifies the type of the parameter. This
argument sets the SQL\_DESC\_PARAMETER\_TYPE field of the IPD. All parameters in
SQL statements that do not call procedures, such as **INSERT** statements, are
*input* *parameters*. Parameters in procedure calls can be input, input/output,
or output parameters. (An application calls **SQLProcedureColumns** to determine
the type of a parameter in a procedure call; parameters whose type cannot be
determined are assumed to be input parameters.)"

"The *InputOutputType* argument is one of the following values:"

- "SQL\_PARAM\_INPUT. The parameter marks a parameter in a SQL statement that
  does not call a procedure, such as an **INSERT** statement, or it marks an
  input parameter in a procedure. For example, the parameters in **INSERT INTO
  Employee VALUES (?, ?, ?)** are input parameters, whereas the parameters in
  **{call AddEmp(?, ?, ?)}** can be, but are not necessarily, input parameters.

  When the statement is executed, the driver sends data for the parameter to
  the data source; the \*\*ParameterValuePtr* buffer must contain a valid input
  value, or the \*\*StrLen\_or\_IndPtr* buffer must contain SQL\_NULL\_DATA,
  SQL\_DATA\_AT\_EXEC, or the result of the SQL\_LEN\_DATA\_AT\_EXEC macro.

  If an application cannot determine the type of a parameter in a procedure
  call, it sets *InputOutputType* to SQL\_PARAM\_INPUT; if the data source
  returns a value for the parameter, the driver discards it."
- "SQL\_PARAM\_INPUT\_OUTPUT. The parameter marks an input/output parameter in a
  procedure. ...

  When the statement is executed, the driver sends data for the parameter to the
  data source; the \*\*ParameterValuePtr* buffer must contain a valid input
  value, or the \*\*StrLen\_or\_IndPtr* buffer must contain SQL\_NULL\_DATA,
  SQL\_DATA\_AT\_EXEC, or the result of the SQL\_LEN\_DATA\_AT\_EXEC macro. After
  the statement is executed, the driver returns data for the parameter to the
  application; if the data source does not return a value for an input/output
  parameter, the driver sets the \*\*StrLen\_or\_IndPtr* buffer to
  SQL\_NULL\_DATA. ..."
- "SQL\_PARAM\_OUTPUT. The parameter marks the return value of a procedure or an
  output parameter in a procedure; in either case, these are known as *output
  parameters*. ...

  After the statement is executed, the driver returns data for the parameter to
  the application, unless the *ParameterValuePtr* and *StrLen\_or\_IndPtr*
  arguments are both null pointers, in which case the driver discards the output
  value. If the data source does not return a value for an output parameter, the
  driver sets the \*\*StrLen\_or\_IndPtr* buffer to SQL\_NULL\_DATA."
- "SQL\_PARAM\_INPUT\_OUTPUT\_STREAM. Indicates that an input/output parameter
  should be streamed. **SQLGetData** can read parameter values in parts.
  *BufferLength* is ignored because the buffer length will be determined at the
  call of **SQLGetData**. The value of the *StrLen\_or\_IndPtr* buffer must
  contain SQL\_NULL\_DATA, SQL\_DEFAULT\_PARAM, SQL\_DATA\_AT\_EXEC, or the
  result of the SQL\_LEN\_DATA\_AT\_EXEC macro. A parameter must be bound as a
  data-at-execution (DAE) parameter at input if it will be streamed at output.
  *ParameterValuePtr* can be any non-null pointer value that will be returned by
  **SQLParamData** as the user-defined token whose value was passed with
  *ParameterValuePtr* for both input and output. For more information, see
  [Retrieving Output Parameters Using
  SQLGetData](../develop-app/retrieving-output-parameters-using-sqlgetdata)."
- "SQL\_PARAM\_OUTPUT\_STREAM. Same as SQL\_PARAM\_INPUT\_OUTPUT\_STREAM, for an
  output parameter. \*\*StrLen\_or\_IndPtr* is ignored at input."

"The following table lists different combinations of *InputOutputType* and
\*\*StrLen\_or\_IndPtr*:"

| *InputOutputType* | \*\*StrLen\_or\_IndPtr* | Outcome | Remark on ParameterValuePtr |
| --- | --- | --- | --- |
| SQL\_PARAM\_INPUT | SQL\_LEN\_DATA\_AT\_EXEC(*len*) or SQL\_DATA\_AT\_EXEC | Input in parts | *ParameterValuePtr* can be any pointer value that will be returned by **SQLParamData** as the user-defined token whose value was passed with *ParameterValuePtr*. |
| SQL\_PARAM\_INPUT | Not SQL\_LEN\_DATA\_AT\_EXEC(*len*) or SQL\_DATA\_AT\_EXEC | Input bound buffer | *ParameterValuePtr* is the address of the input buffer. |
| SQL\_PARAM\_OUTPUT | Ignored at input. | Output bound buffer | *ParameterValuePtr* is the address of the output buffer. |
| SQL\_PARAM\_OUTPUT\_STREAM | Ignored at input. | Streamed output | *ParameterValuePtr* can be any pointer value, which will be returned by **SQLParamData** as the user-defined token whose value was passed with *ParameterValuePtr*. |
| SQL\_PARAM\_INPUT\_OUTPUT | SQL\_LEN\_DATA\_AT\_EXEC(*len*) or SQL\_DATA\_AT\_EXEC | Input in parts and output bound buffer | *ParameterValuePtr* is the address of the output buffer, which will also be returned by **SQLParamData** as the user-defined token whose value was passed with *ParameterValuePtr*. |
| SQL\_PARAM\_INPUT\_OUTPUT | Not SQL\_LEN\_DATA\_AT\_EXEC(*len*) or SQL\_DATA\_AT\_EXEC | Input bound buffer and output bound buffer | *ParameterValuePtr* is the address of the shared input/output buffer. |
| SQL\_PARAM\_INPUT\_OUTPUT\_STREAM | SQL\_LEN\_DATA\_AT\_EXEC(*len*) or SQL\_DATA\_AT\_EXEC | Input in parts and streamed output | *ParameterValuePtr* can be any non-null pointer value, which will be returned by **SQLParamData** as the user-defined token whose value was passed with *ParameterValuePtr* for both input and output. |

"The driver must decide which SQL types are allowed when an application binds an
output or input-output parameter as streamed. The driver manager will not
generate an error for an invalid SQL type."

### SQLBindParameter — BufferLength argument

"For streamed output or streamed input/output parameters, the *BufferLength*
argument is ignored because the buffer length is specified in **SQLGetData**."

### SQLBindParameter — ParameterValuePtr argument

"The *ParameterValuePtr* argument points to a buffer that, when **SQLExecute** or
**SQLExecDirect** is called, contains the actual data for the parameter. The data
must be in the form specified by the *ValueType* argument. This argument sets the
SQL\_DESC\_DATA\_PTR field of the APD. An application can set the
*ParameterValuePtr* argument to a null pointer, as long as *\*StrLen\_or\_IndPtr*
is SQL\_NULL\_DATA or SQL\_DATA\_AT\_EXEC. (This applies only to input or
input/output parameters.)"

### SQLBindParameter — StrLen_or_IndPtr argument

"If *StrLen\_or\_IndPtr* is a null pointer, the driver assumes that all input
parameter values are non-NULL and that character and binary data is
null-terminated. If *InputOutputType* is SQL\_PARAM\_OUTPUT or
SQL\_PARAM\_OUTPUT\_STREAM and *ParameterValuePtr* and *StrLen\_or\_IndPtr* are
both null pointers, the driver discards the output value."

"If the *InputOutputType* argument is SQL\_PARAM\_INPUT\_OUTPUT,
SQL\_PARAM\_OUTPUT, SQL\_PARAM\_INPUT\_OUTPUT\_STREAM, or
SQL\_PARAM\_OUTPUT\_STREAM, *StrLen\_or\_IndPtr* points to a buffer in which the
driver returns SQL\_NULL\_DATA, the number of bytes available to return in
\*\*ParameterValuePtr* (excluding the null-termination byte of character data),
or SQL\_NO\_TOTAL (if the number of bytes available to return cannot be
determined). If the procedure returns one or more result sets, the
\*\*StrLen\_or\_IndPtr* buffer is not guaranteed to be set until all results have
been fetched."

### SQLBindParameter — Retrieving Streamed Output Parameters

"When an application sets *InputOutputType* to SQL\_PARAM\_INPUT\_OUTPUT\_STREAM
or SQL\_PARAM\_OUTPUT\_STREAM, the output parameter value must be retrieved by
one or more calls to **SQLGetData**. When the driver has a streamed output
parameter value to return to the application, it will return
SQL\_PARAM\_DATA\_AVAILABLE in response to a call to the following functions:
**SQLMoreResults**, **SQLExecute**, and **SQLExecDirect**. An application calls
**SQLParamData** to determine which parameter value is available."

### SQLExecute — Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NEED\_DATA, SQL\_STILL\_EXECUTING,
SQL\_ERROR, SQL\_NO\_DATA, SQL\_INVALID\_HANDLE, or SQL\_PARAM\_DATA\_AVAILABLE.

### SQLExecute — SQLSTATE

"When **SQLExecute** returns either SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by **SQLExecute** and
explains each one in the context of this function; the notation "(DM)" precedes
the descriptions of SQLSTATEs returned by the Driver Manager. The return code
associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise."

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
| 22015 | Interval field overflow | *\*StatementText* contained an exact numeric or interval parameter that, when converted to an interval SQL data type, caused a loss of significant digits.*\*StatementText* contained an interval parameter with more than one field that, when converted to a numeric data type in a column, had no representation in the numeric data type.*\*StatementText* contained parameter data that was assigned to an interval SQL type, and there was no representation of the value of the C type in the interval SQL type. Assigning an input/output or output parameter that was an exact numeric or interval SQL type to an interval C type caused a loss of significant digits. When an input/output or output parameter was assigned to an interval C structure, there was no representation of the data in the interval data structure. |
| 22018 | Invalid character value for cast specification | *\*StatementText* contained a C type that was an exact or approximate numeric, a datetime, or an interval data type; the SQL type of the column was a character data type; and the value in the column was not a valid literal of the bound C type. When an input/output or output parameter was returned, the SQL type was an exact or approximate numeric, a datetime, or an interval data type; the C type was SQL\_C\_CHAR; and the value in the column was not a valid literal of the bound SQL type. |
| 22019 | Invalid escape character | The prepared statement associated with *StatementHandle* contained a **LIKE** predicate with an **ESCAPE** in the **WHERE** clause, and the length of the escape character following **ESCAPE** was not equal to 1. |
| 22025 | Invalid escape sequence | The prepared statement associated with *StatementHandle* contained "**LIKE***pattern value***ESCAPE***escape character*" in the **WHERE** clause, and the character following the escape character in the pattern value was not one of "%" or "\_". |
| 23000 | Integrity constraint violation | The prepared statement associated with the *StatementHandle* contained a parameter. The parameter value was NULL for a column defined as NOT NULL in the associated table column, a duplicate value was supplied for a column constrained to contain only unique values, or some other integrity constraint was violated. |
| 24000 | Invalid cursor state | A cursor was positioned on the *StatementHandle* by **SQLFetch** or **SQLFetchScroll**. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL\_NO\_DATA, and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL\_NO\_DATA. A cursor was open on the *StatementHandle*. The prepared statement associated with the *StatementHandle* contained a positioned update or delete statement, and the cursor was positioned before the start of the result set or after the end of the result set. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| 42000 | Syntax error or access violation | The user did not have permission to execute the prepared statement associated with the *StatementHandle*. |
| 44000 | WITH CHECK OPTION violation | The prepared statement associated with *StatementHandle* contained an **INSERT** statement performed on a viewed table or a table derived from the viewed table that was created by specifying **WITH CHECK OPTION**, such that one or more rows affected by the **INSERT** statement will no longer be present in the viewed table. The prepared statement associated with the *StatementHandle* contained an **UPDATE** statement performed on a viewed table or a table derived from the viewed table that was created by specifying **WITH CHECK OPTION**, such that one or more rows affected by the **UPDATE** statement will no longer be present in the viewed table. |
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

### SQLExecute — Comments

"If **SQLExecute** encounters a data-at-execution parameter, it returns
SQL\_NEED\_DATA. The application sends the data using **SQLParamData** and
**SQLPutData**. See [SQLBindParameter](sqlbindparameter-function),
[SQLParamData](sqlparamdata-function), [SQLPutData](sqlputdata-function), and
[Sending Long Data](../develop-app/sending-long-data)."

### SQLExecDirect — Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NEED\_DATA, SQL\_STILL\_EXECUTING,
SQL\_ERROR, SQL\_NO\_DATA, SQL\_INVALID\_HANDLE, or SQL\_PARAM\_DATA\_AVAILABLE.

### SQLExecDirect — SQLSTATE

"When **SQLExecDirect** returns either SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by **SQLExecDirect**
and explains each one in the context of this function; the notation "(DM)"
precedes the descriptions of SQLSTATEs returned by the Driver Manager. The
return code associated with each SQLSTATE value is SQL\_ERROR, unless noted
otherwise."

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01001 | Cursor operation conflict | \**StatementText* contained a positioned update or delete statement, and no rows or more than one row were updated or deleted. (For more information about updates to more than one row, see the description of the SQL\_ATTR\_SIMULATE\_CURSOR *Attribute* in **SQLSetStmtAttr**.) (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01003 | NULL value eliminated in set function | The argument *StatementText* contained a set function (such as **AVG**, **MAX**, **MIN**, and so on), but not the **COUNT** set function, and NULL argument values were eliminated before the function was applied. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | String or binary data returned for an input/output or output parameter resulted in the truncation of nonblank character or non-NULL binary data. If it was a string value, it was right-truncated. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01006 | Privilege not revoked | \**StatementText* contained a **REVOKE** statement, and the user did not have the specified privilege. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01007 | Privilege not granted | *\*StatementText* was a **GRANT** statement, and the user could not be granted the specified privilege. |
| 01S02 | Option value changed | A specified statement attribute was invalid because of implementation working conditions, so a similar value was temporarily substituted. (**SQLGetStmtAttr** can be called to determine what the temporarily substituted value is.) The substitute value is valid for the *StatementHandle* until the cursor is closed, at which point the statement attribute reverts to its previous value. The statement attributes that can be changed are: SQL\_ ATTR\_CONCURRENCY SQL\_ ATTR\_CURSOR\_TYPE SQL\_ ATTR\_KEYSET\_SIZE SQL\_ ATTR\_MAX\_LENGTH SQL\_ ATTR\_MAX\_ROWS SQL\_ ATTR\_QUERY\_TIMEOUT SQL\_ ATTR\_SIMULATE\_CURSOR (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S07 | Fractional truncation | The data returned for an input/output or output parameter was truncated such that the fractional part of a numeric data type was truncated or the fractional portion of the time component of a time, timestamp, or interval data type was truncated. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07002 | COUNT field incorrect | The number of parameters specified in **SQLBindParameter** was less than the number of parameters in the SQL statement contained in \**StatementText*.**SQLBindParameter** was called with *ParameterValuePtr* set to a null pointer, *StrLen\_or\_IndPtr* not set to SQL\_NULL\_DATA or SQL\_DATA\_AT\_EXEC, and *InputOutputType* not set to SQL\_PARAM\_OUTPUT, so that the number of parameters specified in **SQLBindParameter** was greater than the number of parameters in the SQL statement contained in \**StatementText*. |
| 07006 | Restricted data type attribute violation | The data value identified by the *ValueType* argument in **SQLBindParameter** for the bound parameter could not be converted to the data type identified by the *ParameterType* argument in **SQLBindParameter**. The data value returned for a parameter bound as SQL\_PARAM\_INPUT\_OUTPUT or SQL\_PARAM\_OUTPUT could not be converted to the data type identified by the *ValueType* argument in **SQLBindParameter**. (If the data values for one or more rows could not be converted but one or more rows were successfully returned, this function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07007 | Restricted parameter value violation | The parameter type SQL\_PARAM\_INPUT\_OUTPUT\_STREAM is only used for a parameter that sends and receives data in parts. An input bound buffer is not allowed for this parameter type. This error will occur when the parameter type is SQL\_PARAM\_INPUT\_OUTPUT, and when the \**StrLen\_or\_IndPtr* specified in **SQLBindParameter** is not equal to SQL\_NULL\_DATA, SQL\_DEFAULT\_PARAM, SQL\_LEN\_DATA\_AT\_EXEC(len), or SQL\_DATA\_AT\_EXEC. |
| 07S01 | Invalid use of default parameter | A parameter value, set with **SQLBindParameter**, was SQL\_DEFAULT\_PARAM, and the corresponding parameter did not have a default value. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 21S01 | Insert value list does not match column list | \**StatementText* contained an **INSERT** statement, and the number of values to be inserted did not match the degree of the derived table. |
| 21S02 | Degree of derived table does not match column list | \**StatementText* contained a **CREATE VIEW** statement, and the unqualified column list (the number of columns specified for the view in the *column-identifier* arguments of the SQL statement) contained more names than the number of columns in the derived table defined by the *query-specification* argument of the SQL statement. |
| 22001 | String data, right truncation | The assignment of a character or binary value to a column resulted in the truncation of nonblank character data or non-null binary data. |
| 22002 | Indicator variable required but not supplied | NULL data was bound to an output parameter whose *StrLen\_or\_IndPtr* set by **SQLBindParameter** was a null pointer. |
| 22003 | Numeric value out of range | \**StatementText* contained a SQL statement that contained a bound numeric parameter or literal, and the value caused the whole (as opposed to fractional) part of the number to be truncated when assigned to the associated table column. Returning a numeric value (as numeric or string) for one or more input/output or output parameters would have caused the whole (as opposed to fractional) part of the number to be truncated. |
| 22007 | Invalid datetime format | \**StatementText* contained a SQL statement that contained a date, time, or timestamp structure as a bound parameter, and the parameter was, respectively, an invalid date, time, or timestamp. An input/output or output parameter was bound to a date, time, or timestamp C structure, and a value in the returned parameter was, respectively, an invalid date, time, or timestamp. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 22008 | Datetime field overflow | \**StatementText* contained a SQL statement that contained a datetime expression that, when computed, resulted in a date, time, or timestamp structure that was invalid. A datetime expression computed for an input/output or output parameter resulted in a date, time, or timestamp C structure that was invalid. |
| 22012 | Division by zero | \**StatementText* contained a SQL statement that contained an arithmetic expression that caused division by zero. An arithmetic expression calculated for an input/output or output parameter resulted in division by zero. |
| 22015 | Interval field overflow | *\*StatementText* contained an exact numeric or interval parameter that, when converted to an interval SQL data type, caused a loss of significant digits.*\*StatementText* contained an interval parameter with more than one field that, when converted to a numeric data type in a column, had no representation in the numeric data type.*\*StatementText* contained parameter data that was assigned to an interval SQL type, and there was no representation of the value of the C type in the interval SQL type. Assigning an input/output or output parameter that was an exact numeric or interval SQL type to an interval C type caused a loss of significant digits. When an input/output or output parameter was assigned to an interval C structure, there was no representation of the data in the interval data structure. |
| 22018 | Invalid character value for cast specification | *\*StatementText* contained a C type that was an exact or approximate numeric, a datetime, or an interval data type; the SQL type of the column was a character data type; and the value in the column was not a valid literal of the bound C type. When an input/output or output parameter was returned, the SQL type was an exact or approximate numeric, a datetime, or an interval data type; the C type was SQL\_C\_CHAR; and the value in the column was not a valid literal of the bound SQL type. |
| 22019 | Invalid escape character | \**StatementText* contained a SQL statement that contained a **LIKE** predicate with an **ESCAPE** in the **WHERE** clause, and the length of the escape character following **ESCAPE** was not equal to 1. |
| 22025 | Invalid escape sequence | \**StatementText* contained a SQL statement that contained "**LIKE***pattern value***ESCAPE***escape character*" in the **WHERE** clause, and the character following the escape character in the pattern value was not one of "%" or "\_". |
| 23000 | Integrity constraint violation | \**StatementText* contained a SQL statement that contained a parameter or literal. The parameter value was NULL for a column defined as NOT NULL in the associated table column, a duplicate value was supplied for a column constrained to contain only unique values, or some other integrity constraint was violated. |
| 24000 | Invalid cursor state | A cursor was positioned on the *StatementHandle* by **SQLFetch** or **SQLFetchScroll**. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL\_NO\_DATA, and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL\_NO\_DATA. A cursor was open but not positioned on the *StatementHandle*. \**StatementText* contained a positioned update or delete statement, and the cursor was positioned before the start of the result set or after the end of the result set. |
| 34000 | Invalid cursor name | \**StatementText* contained a positioned update or delete statement, and the cursor referenced by the statement being executed was not open. |
| 3D000 | Invalid catalog name | The catalog name specified in *StatementText* was invalid. |
| 3F000 | Invalid schema name | The schema name specified in *StatementText* was invalid. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| 42000 | Syntax error or access violation | \**StatementText* contained a SQL statement that was not preparable or contained a syntax error. The user did not have permission to execute the SQL statement contained in \**StatementText*. |
| 42S01 | Base table or view already exists | \**StatementText* contained a **CREATE TABLE** or **CREATE VIEW** statement, and the table name or view name specified already exists. |
| 42S02 | Base table or view not found | \**StatementText* contained a **DROP TABLE** or a **DROP VIEW** statement, and the specified table name or view name did not exist. \**StatementText* contained an **ALTER TABLE** statement, and the specified table name did not exist. \**StatementText* contained a **CREATE VIEW** statement, and a table name or view name defined by the query specification did not exist. \**StatementText* contained a **CREATE INDEX** statement, and the specified table name did not exist. \**StatementText* contained a **GRANT** or **REVOKE** statement, and the specified table name or view name did not exist. \**StatementText* contained a **SELECT** statement, and a specified table name or view name did not exist. \**StatementText* contained a **DELETE**, **INSERT**, or **UPDATE** statement, and the specified table name did not exist. \**StatementText* contained a **CREATE TABLE** statement, and a table specified in a constraint (referencing a table other than the one being created) did not exist. \**StatementText* contained a **CREATE SCHEMA** statement, and a specified table name or view name did not exist. |
| 42S11 | Index already exists | \**StatementText* contained a **CREATE INDEX** statement, and the specified index name already existed. \**StatementText* contained a **CREATE SCHEMA** statement, and the specified index name already existed. |
| 42S12 | Index not found | \**StatementText* contained a **DROP INDEX** statement, and the specified index name did not exist. |
| 42S21 | Column already exists | \**StatementText* contained an **ALTER TABLE** statement, and the column specified in the **ADD** clause is not unique or identifies an existing column in the base table. |
| 42S22 | Column not found | \**StatementText* contained a **CREATE INDEX** statement, and one or more of the column names specified in the column list did not exist. \**StatementText* contained a **GRANT** or **REVOKE** statement, and a specified column name did not exist. \**StatementText* contained a **SELECT**, **DELETE**, **INSERT**, or **UPDATE** statement, and a specified column name did not exist. \**StatementText* contained a **CREATE TABLE** statement, and a column specified in a constraint (referencing a table other than the one being created) did not exist. \**StatementText* contained a **CREATE SCHEMA** statement, and a specified column name did not exist. |
| 44000 | WITH CHECK OPTION violation | The argument *StatementText* contained an **INSERT** statement performed on a viewed table or a table derived from the viewed table that was created by specifying **WITH CHECK OPTION**, such that one or more rows affected by the **INSERT** statement will no longer be present in the viewed table. The argument *StatementText* contained an **UPDATE** statement performed on a viewed table or a table derived from the viewed table that was created by specifying **WITH CHECK OPTION**, such that one or more rows affected by the **UPDATE** statement will no longer be present in the viewed table. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | (DM) \**StatementText* was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLExecDirect** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The argument *TextLength* was less than or equal to 0 but not equal to SQL\_NTS. A parameter value, set with **SQLBindParameter**, was a null pointer, and the parameter length value was not 0, SQL\_NULL\_DATA, SQL\_DATA\_AT\_EXEC, SQL\_DEFAULT\_PARAM, or less than or equal to SQL\_LEN\_DATA\_AT\_EXEC\_OFFSET. A parameter value, set with **SQLBindParameter**, was not a null pointer; the C data type was SQL\_C\_BINARY or SQL\_C\_CHAR; and the parameter length value was less than 0 but was not SQL\_NTS, SQL\_NULL\_DATA, SQL\_DEFAULT\_PARAM, or SQL\_DATA\_AT\_EXEC, or less than or equal to SQL\_LEN\_DATA\_AT\_EXEC\_OFFSET. A parameter length value bound by **SQLBindParameter** was set to SQL\_DATA\_AT\_EXEC; the SQL type was either SQL\_LONGVARCHAR, SQL\_LONGVARBINARY, or a long data source-specific data type; and the SQL\_NEED\_LONG\_DATA\_LEN information type in **SQLGetInfo** was "Y". |
| HY105 | Invalid parameter type | The value specified for the argument *InputOutputType* in **SQLBindParameter** was SQL\_PARAM\_OUTPUT, and the parameter was an input parameter. |
| HY109 | Invalid cursor position | \**StatementText* contained a positioned update or delete statement, and the cursor was positioned (by **SQLSetPos** or **SQLFetchScroll**) on a row that had been deleted or could not be fetched. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The combination of the current settings of the SQL\_ATTR\_CONCURRENCY and SQL\_ATTR\_CURSOR\_TYPE statement attributes was not supported by the driver or data source. The SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_VARIABLE, and the SQL\_ATTR\_CURSOR\_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### SQLExecDirect — Comments

"If **SQLExecDirect** encounters a data-at-execution parameter, it returns
SQL\_NEED\_DATA. Send the data using **SQLParamData** and **SQLPutData**. See
[SQLBindParameter](sqlbindparameter-function),
[SQLParamData](sqlparamdata-function), [SQLPutData](sqlputdata-function), and
[Sending Long Data](../develop-app/sending-long-data)."

### Retrieving Output Parameters Using SQLGetData

"Before ODBC 3.8, an application could only retrieve the output parameters of a
query with a bound output buffer. However, it is difficult to allocate a very
large buffer when the size of the parameter value is very large (for example, a
large image). ODBC 3.8 introduces a new way to retrieve output parameters in
parts. An application can now call **SQLGetData** with a small buffer multiple
times to retrieve a large parameter value. This is similar to retrieving large
column data."

"To bind an output parameter or input/output parameter to be retrieved in parts,
call **SQLBindParameter** with the *InputOutputType* argument set to
SQL\_PARAM\_OUTPUT\_STREAM or SQL\_PARAM\_INPUT\_OUTPUT\_STREAM. With
SQL\_PARAM\_INPUT\_OUTPUT\_STREAM, an application can use **SQLPutData** to input
data into the parameter, and then use **SQLGetData** to retrieve the output
parameter. The input data must be in the data-at-execution (DAE) form, using
**SQLPutData** instead of binding it to a preallocated buffer."

"1. For each parameter, call **SQLBindParameter** with *InputOutputType* set to
SQL\_PARAM\_OUTPUT\_STREAM and *ParameterValuePtr* set to a token, such as a
parameter number, a pointer to data, or a pointer to a structure that the
application uses to bind input parameters. This example will use the parameter
ordinal as the token.
2. Execute the query with **SQLExecDirect** or **SQLExecute**.
SQL\_PARAM\_DATA\_AVAILABLE will be returned, indicating that there are streamed
output parameters available for retrieval.
3. Call **SQLParamData** to get the parameter that is available for retrieval.
**SQLParamData** will return SQL\_PARAM\_DATA\_AVAILABLE with the token of the
first available parameter, which is set in **SQLBindParameter** (step 1). The
token is returned in the buffer that the *ValuePtrPtr* points to.
4. Call **SQLGetData** with the argument *Col*\_or\_*Param\_Num* set to the
parameter ordinal to retrieve the data of the first available parameter. If
**SQLGetData** returns SQL\_SUCCESS\_WITH\_INFO and SQLState 01004 (data
truncated), and the type is variable length on both the client and server, there
is more data to retrieve from the first available parameter. You can continue to
call **SQLGetData** until it returns SQL\_SUCCESS or SQL\_SUCCESS\_WITH\_INFO
with a different **SQLState**.
5. Repeat step 3 and step 4 to retrieve the current parameter.
6. Call **SQLParamData** again. If it returns anything except
SQL\_PARAM\_DATA\_AVAILABLE, there is no more streamed parameter data to
retrieve, and the return code will be the return code of the next statement that
is executed.
7. Call **SQLMoreResults** to process the next set of parameters until it
returns SQL\_NO\_DATA. **SQLMoreResults** will return SQL\_NO\_DATA in this
example if the statement attribute SQL\_ATTR\_PARAMSET\_SIZE was set to 1.
Otherwise, **SQLMoreResults** will return SQL\_PARAM\_DATA\_AVAILABLE to indicate
that there are streamed output parameters available for the next set of
parameters to retrieve."

"The order of the returned streamed output or input/output parameters is driver
specific and might not always be the same as the order specified in the query."

"If the application does not call **SQLGetData** in step 4, the parameter value
is discarded. Similarly, if the application calls **SQLParamData** before all of
a parameter value has been read by **SQLGetData**, the remainder of the value is
discarded, and the application can process the next parameter."

"If the application calls **SQLMoreResults** before all streamed output
parameters are processed (**SQLParamData** does still return
SQL\_PARAM\_DATA\_AVAILABLE), all remaining parameters are discarded. Similarly,
if the application calls **SQLMoreResults** before all of a parameter value has
been read by **SQLGetData**, the remainder of the value and all remaining
parameters are discarded, and the application can continue to process the next
parameter set."

"Note that an application can specify the C data type in both
**SQLBindParameter** and **SQLGetData**. The C data type specified with
**SQLGetData** overrides the C data type specified in **SQLBindParameter**,
unless the C data type specified in **SQLGetData** is SQL\_APD\_TYPE."

"Although a streamed output parameter is more useful when the data type of the
output parameter is of type BLOB, this functionality can also be used with any
data type. The data types supported by streamed output parameters are specified
in the driver."

"If there are SQL\_PARAM\_INPUT\_OUTPUT\_STREAM parameters to be processed,
**SQLExecute** or **SQLExecDirect** will return SQL\_NEED\_DATA first. An
application can call **SQLParamData** and **SQLPutData** to send DAE parameter
data. When all DAE input parameters are processed, **SQLParamData** returns
SQL\_PARAM\_DATA\_AVAILABLE to indicate streamed output parameters are
available."

"When there are streamed output parameters and bound output parameters to be
processed, the driver determines the order for processing output parameters. So,
if an output parameter is bound to a buffer (the **SQLBindParameter** parameter
*InputOutputType* is set to SQL\_PARAM\_INPUT\_OUTPUT or SQL\_PARAM\_OUTPUT), the
buffer may not be populated until **SQLParamData** returns SQL\_SUCCESS or
SQL\_SUCCESS\_WITH\_INFO. An application should read a bound buffer only after
**SQLParamData** returns SQL\_SUCCESS or SQL\_SUCCESS\_WITH\_INFO that is after
all streamed output parameters are processed."

"The data source can return a warning and result set, in addition to the
streamed output parameter. In general, warnings and result sets are processed
separately from a streamed output parameter by calling **SQLMoreResults**.
Process warnings and the result set before processing the streamed output
parameter."

| Scenario | Return value from SQLExecute or SQLExecDirect | What to do next |
| --- | --- | --- |
| Data only includes streamed output parameters | SQL\_PARAM\_DATA\_AVAILABLE | Use **SQLParamData** and **SQLGetData** to retrieve streamed output parameters. |
| Data includes a result set and streamed output parameters | SQL\_SUCCESS | Retrieve the result set with **SQLBindCol** and **SQLGetData**. Call **SQLMoreResults** to start processing streamed output parameters. It should return SQL\_PARAM\_DATA\_AVAILABLE. Use **SQLParamData** and **SQLGetData** to retrieve streamed output parameters. |
| Data includes a warning message and streamed output parameters | SQL\_SUCCESS\_WITH\_INFO | Use **SQLGetDiagRec** and **SQLGetDiagField** to process warning messages. Call **SQLMoreResults** to start processing streamed output parameters. It should return SQL\_PARAM\_DATA\_AVAILABLE. Use **SQLParamData** and **SQLGetData** to retrieve streamed output parameters. |
| Data includes a warning message, result set and streamed output parameters | SQL\_SUCCESS\_WITH\_INFO | Use **SQLGetDiagRec** and **SQLGetDiagField** to process warning messages. Then call **SQLMoreResults** to start processing the result set. Retrieve a result set with **SQLBindCol** and **SQLGetData**. Call **SQLMoreResults** to start processing streamed output parameters. **SQLMoreResults** should return SQL\_PARAM\_DATA\_AVAILABLE. Use **SQLParamData** and **SQLGetData** to retrieve streamed output parameters. |
| Query with DAE input parameters, for example, a streamed input/output (DAE) parameter | SQL NEED\_DATA | Call **SQLParamData** and **SQLPutData** to send DAE input parameter data. After all DAE input parameters are processed, **SQLParamData** can return any return code that **SQLExecute** and **SQLExecDirect** can return. The cases in this table can then be applied. If the return code is SQL\_PARAM\_DATA\_AVAILABLE, streamed output parameters are available. An application must call **SQLParamData** again to retrieve the token for the streamed output parameter, as described in the first row of this table. If the return code is SQL\_SUCCESS, either there is a result set to process or the processing is complete. If the return code is SQL\_SUCCESS\_WITH\_INFO, there are warning messages to process. |

"After **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** returns
SQL\_PARAM\_DATA\_AVAILABLE, a function sequence error will result if an
application calls a function that is not in the following list:"

- **SQLAllocHandle** / **SQLAllocHandleStd**
- **SQLDataSources** / **SQLDrivers**
- **SQLGetInfo** / **SQLGetFunctions**
- **SQLGetConnectAttr** / **SQLGetEnvAttr** / **SQLGetDescField** / **SQLGetDescRec**
- **SQLNumParams**
- **SQLDescribeParam**
- **SQLNativeSql**
- **SQLParamData**
- **SQLMoreResults**
- **SQLGetDiagField** / **SQLGetDiagRec**
- **SQLCancel**
- **SQLCancelHandle** (with statement handle)
- **SQLFreeStmt** (with Option = SQL\_CLOSE, SQL\_DROP or SQL\_UNBIND)
- **SQLCloseCursor**
- **SQLDisconnect**
- **SQLFreeHandle** (with HandleType = SQL\_HANDLE\_STMT)
- **SQLGetStmtAttr**

"Applications can still use **SQLSetDescField** or **SQLSetDescRec** to set the
binding information. Field mapping will not be changed. However, fields inside
the descriptor might return new values. For example,
SQL\_DESC\_PARAMETER\_TYPE might return SQL\_PARAM\_INPUT\_OUTPUT\_STREAM or
SQL\_PARAM\_OUTPUT\_STREAM."

### SQLParamData — Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NEED\_DATA, SQL\_NO\_DATA,
SQL\_STILL\_EXECUTING, SQL\_ERROR, SQL\_INVALID\_HANDLE, or
SQL\_PARAM\_DATA\_AVAILABLE.

### SQLParamData — SQLSTATE

"When **SQLParamData** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values typically returned by
**SQLParamData** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL\_ERROR,
unless noted otherwise."

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07006 | Restricted data type attribute violation | The data value identified by the *ValueType* argument in **SQLBindParameter** for the bound parameter could not be converted to the data type identified by the *ParameterType* argument in **SQLBindParameter**. The data value returned for a parameter bound as SQL\_PARAM\_INPUT\_OUTPUT or SQL\_PARAM\_OUTPUT could not be converted to the data type identified by the *ValueType* argument in **SQLBindParameter**. (If the data values for one or more rows could not be converted, but one or more rows were successfully returned, this function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22026 | String data, length mismatch | The SQL\_NEED\_LONG\_DATA\_LEN information type in **SQLGetInfo** was "Y", and less data was sent for a long parameter (the data type was SQL\_LONGVARCHAR, SQL\_LONGVARBINARY, or a long data source-specific data type) than was specified with the *StrLen\_or\_IndPtr* argument in **SQLBindParameter**. The SQL\_NEED\_LONG\_DATA\_LEN information type in **SQLGetInfo** was "Y", and less data was sent for a long column (the data type was SQL\_LONGVARCHAR, SQL\_LONGVARBINARY, or a long data source-specific data type) than was specified in the length buffer corresponding to a column in a row of data that was added or updated with **SQLBulkOperations** or updated with **SQLSetPos**. |
| 40001 | Serialization failure | The transaction was rolled back because of a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*; the function was then called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) The previous function call was not a call to **SQLExecDirect**, **SQLExecute**, **SQLBulkOperations**, or **SQLSetPos** where the return code was SQL\_NEED\_DATA, or the previous function call was a call to **SQLPutData**. The previous function call was a call to **SQLParamData**. (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLParamData** function was called. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called.**SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. **SQLCancel** was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver that corresponds to the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### SQLParamData — argument rules and Comments

"*ValuePtrPtr* [Output] Pointer to a buffer in which to return the address of the
*ParameterValuePtr* buffer specified in **SQLBindParameter** (for parameter
data) or the address of the *TargetValuePtr* buffer specified in **SQLBindCol**
(for column data), as contained in the SQL\_DESC\_DATA\_PTR descriptor record
field."

"**SQLParamData** can be called to retrieve streamed output parameters. When
**SQLMoreResults**, **SQLExecute**, **SQLGetData**, or **SQLExecDirect** returns
SQL\_PARAM\_DATA\_AVAILABLE, call **SQLParamData** to determine which parameter
has a value available. For more information about SQL\_PARAM\_DATA\_AVAILABLE
and streamed output parameters, see [Retrieving Output Parameters Using
SQLGetData](../develop-app/retrieving-output-parameters-using-sqlgetdata)."

### SQLPutData — Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING, SQL\_ERROR, or
SQL\_INVALID\_HANDLE.

### SQLPutData — SQLSTATE

"When **SQLPutData** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by **SQLPutData**
and explains each one in the context of this function; the notation "(DM)"
precedes the descriptions of SQLSTATEs returned by the Driver Manager. The
return code associated with each SQLSTATE value is SQL\_ERROR, unless noted
otherwise."

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | String or binary data returned for an output parameter resulted in the truncation of nonblank character or non-NULL binary data. If it was a string value, it was right-truncated. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07006 | Restricted data type attribute violation | The data value identified by the *ValueType* argument in **SQLBindParameter** for the bound parameter could not be converted to the data type identified by the *ParameterType* argument in **SQLBindParameter**. |
| 07S01 | Invalid use of default parameter | A parameter value, set with **SQLBindParameter**, was SQL\_DEFAULT\_PARAM, and the corresponding parameter did not have a default value. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22001 | String data, right truncation | The assignment of a character or binary value to a column resulted in the truncation of nonblank (character) or non-null (binary) characters or bytes. The SQL\_NEED\_LONG\_DATA\_LEN information type in **SQLGetInfo** was "Y", and more data was sent for a long parameter (the data type was SQL\_LONGVARCHAR, SQL\_LONGVARBINARY, or a long data source-specific data type) than was specified with the *StrLen\_or\_IndPtr* argument in **SQLBindParameter**. The SQL\_NEED\_LONG\_DATA\_LEN information type in **SQLGetInfo** was "Y", and more data was sent for a long column (the data type was SQL\_LONGVARCHAR, SQL\_LONGVARBINARY, or a long data source-specific data type) than was specified in the length buffer corresponding to a column in a row of data that was added or updated with **SQLBulkOperations** or updated with **SQLSetPos**. |
| 22003 | Numeric value out of range | The data sent for a bound numeric parameter or column caused the whole (as opposed to fractional) part of the number to be truncated when assigned to the associated table column. Returning a numeric value (as numeric or string) for one or more input/output or output parameters would have caused the whole (as opposed to fractional) part of the number to be truncated. |
| 22007 | Invalid datetime format | The data sent for a parameter or column that was bound to a date, time, or timestamp structure was, respectively, an invalid date, time, or timestamp. An input/output or output parameter was bound to a date, time, or timestamp C structure, and a value in the returned parameter was, respectively, an invalid date, time, or timestamp. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 22008 | Datetime field overflow | A datetime expression computed for an input/output or output parameter resulted in a date, time, or timestamp C structure that was invalid. |
| 22012 | Division by zero | An arithmetic expression calculated for an input/output or output parameter resulted in division by zero. |
| 22015 | Interval field overflow | The data sent for an exact numeric or interval column or parameter to an interval SQL data type caused a loss of significant digits. Data was sent for an interval column or parameter with more than one field, was converted to a numeric data type, and had no representation in the numeric data type. The data sent for column or parameter data was assigned to an interval SQL type, and there was no representation of the value of the C type in the interval SQL type. The data sent for an exact numeric or interval C column or parameter to an interval C type caused a loss of significant digits. The data sent for column or parameter data was assigned to an interval C structure, and there was no representation of the data in the interval data structure. |
| 22018 | Invalid character value for cast specification | The C type was an exact or approximate numeric, a datetime, or an interval data type; the SQL type of the column was a character data type; and the value in the column or parameter was not a valid literal of the bound C type. The SQL type was an exact or approximate numeric, a datetime, or an interval data type; the C type was SQL\_C\_CHAR; and the value in the column or parameter was not a valid literal of the bound SQL type. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | (DM) The argument *DataPtr* was a null pointer, and the argument *StrLen\_or\_Ind* was not 0, SQL\_DEFAULT\_PARAM, or SQL\_NULL\_DATA. |
| HY010 | Function sequence error | (DM) The previous function call was not a call to **SQLPutData** or **SQLParamData**. (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the SQLPutData function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY019 | Non-character and non-binary data sent in pieces | **SQLPutData** was called more than once for a parameter or column, and it was not being used to send character C data to a column with a character, binary, or data source-specific data type or to send binary C data to a column with a character, binary, or data source-specific data type. |
| HY020 | Attempt to concatenate a null value | **SQLPutData** was called more than once since the call that returned SQL\_NEED\_DATA, and in one of those calls, the *StrLen\_or\_Ind* argument contained SQL\_NULL\_DATA or SQL\_DEFAULT\_PARAM. |
| HY090 | Invalid string or buffer length | The argument *DataPtr* was not a null pointer, and the argument *StrLen\_or\_Ind* was less than 0 but not equal to SQL\_NTS or SQL\_NULL\_DATA. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### SQLPutData — argument rules

"*DataPtr* [Input] Pointer to a buffer containing the actual data for the
parameter or column. The data must be in the C data type specified in the
*ValueType* argument of **SQLBindParameter** (for parameter data) or the
*TargetType* argument of **SQLBindCol** (for column data)."

"*StrLen\_or\_Ind* [Input] Length of \**DataPtr*. Specifies the amount of data
sent in a call to **SQLPutData**. The amount of data can vary with each call for
a given parameter or column. *StrLen\_or\_Ind* is ignored unless it meets one of
the following conditions:

- *StrLen\_or\_Ind* is SQL\_NTS, SQL\_NULL\_DATA, or SQL\_DEFAULT\_PARAM.
- The C data type specified in **SQLBindParameter** or **SQLBindCol** is
  SQL\_C\_CHAR or SQL\_C\_BINARY.
- The C data type is SQL\_C\_DEFAULT, and the default C data type for the
  specified SQL data type is SQL\_C\_CHAR or SQL\_C\_BINARY.

For all other types of C data, if *StrLen\_or\_Ind* is not SQL\_NULL\_DATA or
SQL\_DEFAULT\_PARAM, the driver assumes that the size of the \**DataPtr* buffer
is the size of the C data type specified with *ValueType* or *TargetType* and
sends the entire data value."

### SQLGetData — Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA, SQL\_STILL\_EXECUTING,
SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLGetData — SQLSTATE

"When **SQLGetData** returns either SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by **SQLGetData**
and explains each one in the context of this function; the notation "(DM)"
precedes the descriptions of SQLSTATEs returned by the Driver Manager. The
return code associated with each SQLSTATE value is SQL\_ERROR, unless noted
otherwise."

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | Not all of the data for the specified column, *Col\_or\_Param\_Num*, could be retrieved in a single call to the function. SQL\_NO\_TOTAL or the length of the data remaining in the specified column prior to the current call to **SQLGetData** is returned in \*\*StrLen\_or\_IndPtr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) For more information on using multiple calls to **SQLGetData** for a single column, see "Comments." |
| 01S07 | Fractional truncation | The data returned for one or more columns was truncated. For numeric data types, the fractional part of the number was truncated. For time, timestamp, and interval data types containing a time component, the fractional portion of the time was truncated. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07006 | Restricted data type attribute violation | The data value of a column in the result set cannot be converted to the C data type specified by the argument *TargetType*. |
| 07009 | Invalid descriptor index | The value specified for the argument *Col\_or\_Param\_Num* was 0, and the SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_OFF. The value specified for the argument *Col\_or\_Param\_Num* was greater than the number of columns in the result set. The *Col\_or\_Param\_Num* value was not equal to the ordinal of the parameter that is available. (DM) The specified column was bound. This description does not apply to drivers that return the SQL\_GD\_BOUND bitmask for the SQL\_GETDATA\_EXTENSIONS option in **SQLGetInfo**. (DM) The number of the specified column was less than or equal to the number of the highest bound column. This description does not apply to drivers that return the SQL\_GD\_ANY\_COLUMN bitmask for the SQL\_GETDATA\_EXTENSIONS option in **SQLGetInfo**. (DM) The application has already called **SQLGetData** for the current row; the number of the column specified in the current call was less than the number of the column specified in the preceding call; and the driver does not return the SQL\_GD\_ANY\_ORDER bitmask for the SQL\_GETDATA\_EXTENSIONS option in **SQLGetInfo**. (DM) The *TargetType* argument was SQL\_ARD\_TYPE, and the *Col\_or\_Param\_Num* descriptor record in the ARD failed the consistency check. (DM) The *TargetType* argument was SQL\_ARD\_TYPE, and the value in the SQL\_DESC\_COUNT field of the ARD was less than the *Col\_or\_Param\_Num* argument. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22002 | Indicator variable required but not supplied | *StrLen\_or\_IndPtr* was a null pointer and NULL data was retrieved. |
| 22003 | Numeric value out of range | Returning the numeric value (as numeric or string) for the column would have caused the whole (as opposed to fractional) part of the number to be truncated. For more information, see [Appendix D: Data Types](../appendixes/appendix-d-data-types). |
| 22007 | Invalid datetime format | The character column in the result set was bound to a C date, time, or timestamp structure, and the value in the column was an invalid date, time, or timestamp, respectively. For more information, see [Appendix D: Data Types](../appendixes/appendix-d-data-types). |
| 22012 | Division by zero | A value from an arithmetic expression that resulted in division by zero was returned. |
| 22015 | Interval field overflow | Assigning from an exact numeric or interval SQL type to an interval C type caused a loss of significant digits in the leading field. When returning data to an interval C type, there was no representation of the value of the SQL type in the interval C type. |
| 22018 | Invalid character value for cast specification | A character column in the result set was returned to a character C buffer, and the column contained a character for which there was no representation in the character set of the buffer. The C type was an exact or approximate numeric, a datetime, or an interval data type; the SQL type of the column was a character data type; and the value in the column was not a valid literal of the bound C type. |
| 24000 | Invalid cursor state | (DM) The function was called without first calling **SQLFetch** or **SQLFetchScroll** to position the cursor on the row of data required. (DM) The *StatementHandle* was in an executed state, but no result set was associated with the *StatementHandle*. A cursor was open on the *StatementHandle* and **SQLFetch** or **SQLFetchScroll** had been called, but the cursor was positioned before the start of the result set or after the end of the result set. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY003 | Program type out of range | (DM) The argument *TargetType* was not a valid data type, SQL\_C\_DEFAULT, SQL\_ARD\_TYPE (in case of retrieving column data), or SQL\_APD\_TYPE (in case of retrieving parameter data). (DM) The argument *Col\_or\_Param\_Num* was 0, and the argument *TargetType* was not SQL\_C\_BOOKMARK for a fixed-length bookmark or SQL\_C\_VARBOOKMARK for a variable-length bookmark. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*, and then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application, and then the function was called again on the *StatementHandle*. |
| HY009 | Invalid use of null pointer | (DM) The argument *TargetValuePtr* was a null pointer. |
| HY010 | Function sequence error | (DM) The specified *StatementHandle* was not in an executed state. The function was called without first calling **SQLExecDirect**, **SQLExecute** or a catalog function. (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLGetData** function was called. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) The *StatementHandle* was in an executed state, but no result set was associated with the *StatementHandle*. A call to **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** returned SQL\_PARAM\_DATA\_AVAILABLE, but **SQLGetData** was called, instead of **SQLParamData**. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. The value specified for argument *BufferLength* was less than 4, the *Col\_or\_Param\_Num* argument was set to 0, and the driver was an ODBC 2\*.x\* driver. |
| HY109 | Invalid cursor position | The cursor was positioned (by **SQLSetPos**, **SQLFetch**, **SQLFetchScroll**, or **SQLBulkOperations**) on a row that had been deleted or could not be fetched. The cursor was a forward-only cursor, and the rowset size was greater than one. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The driver or data source does not support use of **SQLGetData** with multiple rows in **SQLFetchScroll**. This description does not apply to drivers that return the SQL\_GD\_BLOCK bitmask for the SQL\_GETDATA\_EXTENSIONS option in **SQLGetInfo**. The driver or data source does not support the conversion specified by the combination of the *TargetType* argument and the SQL data type of the corresponding column. This error applies only when the SQL data type of the column was mapped to a driver-specific SQL data type. The driver supports only ODBC 2\*.x\*, and the argument *TargetType* was one of the following: SQL\_C\_NUMERIC SQL\_C\_SBIGINT SQL\_C\_UBIGINT and any of the interval C data types listed in [C Data Types](../appendixes/c-data-types) in Appendix D: Data Types. The driver only supports ODBC versions prior to 3.50, and the argument *TargetType* was SQL\_C\_GUID. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver corresponding to the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### SQLGetData — argument rules and Comments

"*Col\_or\_Param\_Num* [Input] For retrieving column data, it is the number of the
column for which to return data. Result set columns are numbered in increasing
column order starting at 1. The bookmark column is column number 0; this can be
specified only if bookmarks are enabled.

For retrieving parameter data, it is the ordinal of the parameter, which starts
at 1."

"*TargetType* [Input] The type identifier of the C data type of the
\*\*TargetValuePtr* buffer. ... If *TargetType* is SQL\_APD\_TYPE, **SQLGetData**
will use the same C data type that was specified in **SQLBindParameter**.
Otherwise, the C data type specified in **SQLGetData** overrides the C data type
specified in **SQLBindParameter**. If it is SQL\_C\_DEFAULT, the driver selects
the default C data type based on the SQL data type of the source."

"*TargetValuePtr* [Output] Pointer to the buffer in which to return the data.
*TargetValuePtr* cannot be NULL."

"*BufferLength* [Input] Length of the \*\*TargetValuePtr* buffer in bytes. ...
**SQLGetData** returns SQLSTATE HY090 (Invalid string or buffer length) when
*BufferLength* is less than 0 but not when *BufferLength* is 0."

"*StrLen\_or\_IndPtr* [Output] Pointer to the buffer in which to return the
length or indicator value. If this is a null pointer, no length or indicator
value is returned. This returns an error when the data being fetched is NULL."

"**SQLGetData** returns the data in a specified column. **SQLGetData** can be
called only after one or more rows have been fetched from the result set by
**SQLFetch**, **SQLFetchScroll**, or **SQLExtendedFetch**. ... For information
about using **SQLGetData** with streamed output parameters, see [Retrieving
Output Parameters Using
SQLGetData](../develop-app/retrieving-output-parameters-using-sqlgetdata)."

"Drivers can relax any of these restrictions. To determine what restrictions a
driver relaxes, an application calls **SQLGetInfo** with any of the following
SQL\_GETDATA\_EXTENSIONS options:

- SQL\_GD\_OUTPUT\_PARAMS = **SQLGetData** can be called to return output
  parameter values. For more information, see [Retrieving Output Parameters
  Using SQLGetData](../develop-app/retrieving-output-parameters-using-sqlgetdata).
- SQL\_GD\_ANY\_COLUMN. ...
- SQL\_GD\_ANY\_ORDER. ...
- SQL\_GD\_BLOCK. ...
- SQL\_GD\_BOUND. ..."

"## Retrieving Streamed Output Parameters

If a driver supports streamed output parameters, an application can call
**SQLGetData** with a small buffer many times to retrieve a large parameter
value. For more information about streamed output parameter, see [Retrieving
Output Parameters Using
SQLGetData](../develop-app/retrieving-output-parameters-using-sqlgetdata)."

## Contract

- **Bind acceptance.** `SQLBindParameter` accepts
  `SQL_PARAM_INPUT_OUTPUT_STREAM` (8) and `SQL_PARAM_OUTPUT_STREAM` (16) and
  returns `SQL_SUCCESS` (host-local, no sidecar frame). The binding is stored on
  the APD and IPD; `SQL_DESC_PARAMETER_TYPE` reports 8/16 on the IPD (the
  reference's field) and on the APD (the host mirrors the binding there). The
  APD/IPD `SQL_DESC_COUNT` grows to the highest bound parameter number, as for
  the other kinds.
- **Kind 8 indicator rule (reference).** The `StrLen_or_IndPtr` buffer must
  contain `SQL_NULL_DATA`, `SQL_DEFAULT_PARAM`, `SQL_DATA_AT_EXEC`, or the
  result of `SQL_LEN_DATA_AT_EXEC(len)`; a parameter must be bound as a
  data-at-execution (DAE) parameter at input if it will be streamed at output.
  `ParameterValuePtr` can be any non-null pointer value (the token returned by
  `SQLParamData`). The rule is enforced at execute time (`07007`), not at bind
  time.
- **Kind 16 indicator and buffer rules (reference).** `SQL_PARAM_OUTPUT_STREAM`
  is "Same as SQL_PARAM_INPUT_OUTPUT_STREAM, for an output parameter.
  \*\*StrLen_or_IndPtr* is ignored at input." The combination table marks its
  indicator "Ignored at input" and its `ParameterValuePtr` "can be any pointer
  value, which will be returned by **SQLParamData** as the user-defined token".
  The `StrLen_or_IndPtr` argument adds: "If *InputOutputType* is
  SQL_PARAM_OUTPUT or SQL_PARAM_OUTPUT_STREAM and *ParameterValuePtr* and
  *StrLen_or_IndPtr* are both null pointers, the driver discards the output
  value." Therefore kind 16 binds with an ordinary length indicator, a null
  indicator, a DAE marker, or both pointers null. `BufferLength` is ignored for
  streamed output/input-output parameters because the buffer length is
  specified in `SQLGetData`; the host's existing negative-`BufferLength`
  `HY090` gate (the reference's DM rule) still applies.
- **Bind-time argument rules.** The general `SQLBindParameter` rules still
  apply to kinds 8 and 16: `ParameterNumber < 1` or above the host cap is
  `07009`; an invalid kind is `HY105`; an unknown `ValueType` is `HY003`; an
  invalid `ParameterType` is `HY004`; both `ParameterValuePtr` and
  `StrLen_or_IndPtr` null is `HY009` for kind 8 (it is not `SQL_PARAM_OUTPUT`)
  and is accepted for kind 16 (discards the output value); a negative
  `BufferLength` is `HY090`; a mapped `ColumnSize`/`DecimalDigits` out of range
  is `HY104`; a null value pointer with an ordinary indicator is `HY009` (the
  host rule). A failed bind leaves the earlier binding and both
  `SQL_DESC_COUNT` headers unchanged.
- **Execute-time `07007` (kind 8).** At `SQLExecute` and `SQLExecDirect`, a
  `SQL_PARAM_INPUT_OUTPUT_STREAM` binding whose indicator is not
  `SQL_NULL_DATA`, `SQL_DEFAULT_PARAM`, `SQL_LEN_DATA_AT_EXEC(len)`, or
  `SQL_DATA_AT_EXEC` is `SQL_ERROR`/`07007` ("Restricted parameter value
  violation"). An ordinary length, `SQL_NTS`, any other negative value above
  `SQL_LEN_DATA_AT_EXEC_OFFSET` (-100), and a null `StrLen_or_IndPtr` (the
  driver assumes a non-NULL input value) are input bound buffers and are
  `07007`. The reference's `07007` row has a typo naming
  `SQL_PARAM_INPUT_OUTPUT`; the rule applies to
  `SQL_PARAM_INPUT_OUTPUT_STREAM` (the row's first sentence names it, and the
  `InputOutputType` rules require the four indicators for kind 8).
- **Kind 16 is not `07007`.** `SQL_PARAM_OUTPUT_STREAM` ignores its indicator at
  input, so no indicator value is `07007`.
- **Execute-time `HYC00` partial boundary.** After the `07007` check, a
  statement with any streamed-kind binding (kind 8 or 16) returns
  `SQL_ERROR`/`HYC00` ("Optional feature not implemented: streamed parameters")
  at `SQLExecute`/`SQLExecDirect`, before any execute frame and before the
  data-at-execution `SQL_NEED_DATA` path. This covers kind 8 with any of the
  four allowed indicators (including `SQL_DATA_AT_EXEC` and
  `SQL_LEN_DATA_AT_EXEC(len)`, which would otherwise enter `SQL_NEED_DATA`) and
  kind 16 with any indicator (including `SQL_DATA_AT_EXEC`, an ordinary length,
  a null indicator, and both pointers null).
- **Precedence at execute.** The existing gates run first (handle/connection,
  prepared state for `SQLExecute`, open cursor `24000`, multi-row parameter
  array size `HYC00`). Then the kind-8 `07007` check, then the streamed-kind
  `HYC00` check, then the existing output-capability check, the DAE
  `SQL_NEED_DATA` path, the parameter conversion, and the request. The
  streamed-kind `HYC00` and the output-capability `HYC00` share a SQLSTATE, so
  their relative order is not observable in the SQLSTATE.
- **State.** The execute-time `07007` and `HYC00` are validation failures before
  any request: no frame is sent, the binding remains in the APD, the prepared
  state is unchanged for `SQLExecute` (a later rebind and execute succeeds),
  and a directly executed statement stays idle.
- **Host-local.** The bind acceptance and the execute-time checks are decided
  entirely in the host; no sidecar request is sent for a bind or for a rejected
  execute. The remaining streaming slice is deferred.

## Frozen wire scope

- This contract is host-local. No request is sent at bind time for any kind; the
  existing host-local test `bind_parameter_is_host_local_across_bind_rebind_and_null`
  (`test-harness/tests/statement_bind_parameter.rs`) asserts the sidecar sees no
  frame across bind, rebind, and a null bind.
- A streamed-kind bind is stored on the APD/IPD like the other kinds, but the
  execute-time `07007`/`HYC00` checks reject before the APD snapshot is sent, so
  a streamed-kind binding never reaches the wire.
- No proto message, mock sidecar, sample, capability bit, or sidecar-side
  behavior changes. The `SQL_PARAM_DATA_AVAILABLE` state machine, `SQLGetData`
  on parameters, the `SQLParamData` token, `SQLMoreResults` for streamed output,
  and deferred bound output write-back belong to the deferred future slice.

## Conformance cases

Host-local SDK cases, not baseline captures. One row per case. "Frame" says
whether the mock must receive a request; a bind never sends one, and a rejected
execute sends none, so every row is "no". The cases are in
`test-harness/tests/statement_bind_parameter.rs`.

| Case | API | Input | Expected | Frame |
| --- | --- | --- | --- | --- |
| `bind_parameter_argument_rules_match_the_reference` (updated) | `SQLBindParameter` | kinds 1, 2, 4, 8, 16 with valid arguments | `SQL_SUCCESS` for every kind; `HY105` only for an invalid kind | no |
| `bind_parameter_accepts_streamed_kinds_and_reports_parameter_type` | `SQLBindParameter` + `SQLGetDescField` | kind 8 with `SQL_DATA_AT_EXEC`; kind 16 with `SQL_DATA_AT_EXEC`; kind 16 with an ordinary length, a null indicator, and both pointers null; kind 8 with both pointers null | `SQL_SUCCESS` for the streamed binds; `SQL_DESC_PARAMETER_TYPE` = 8/16 on IPD and APD records 1/2; `HY009` for kind 8 both null | no |
| `streamed_input_output_parameter_with_an_input_buffer_is_07007_at_execute` | `SQLExecute` | prepared statement; kind 8 with indicator 9, `SQL_NTS`, and a null indicator; then rebind as input and execute; a second statement with kind 8 indicator 9 plus a DAE input binding | `SQL_ERROR`/`07007` each, no frame; the prepared state survives (rebind executes and fetches `Carol`); `07007` precedes the DAE path | no |
| `streamed_input_output_parameter_with_an_input_buffer_is_07007_at_exec_direct` | `SQLExecDirect` | kind 8 with indicator 9 | `SQL_ERROR`/`07007`, no frame | no |
| `streamed_parameter_with_an_allowed_indicator_is_hyc00_at_execute` | `SQLExecute` | kind 8 with `SQL_NULL_DATA`, `SQL_DEFAULT_PARAM`, `SQL_DATA_AT_EXEC`, `SQL_LEN_DATA_AT_EXEC(10)`; kind 16 with `SQL_DATA_AT_EXEC`, an ordinary length, and both pointers null | `SQL_ERROR`/`HYC00` each, no frame | no |
| `streamed_parameter_with_an_allowed_indicator_is_hyc00_at_exec_direct` | `SQLExecDirect` | kind 8 with `SQL_DATA_AT_EXEC` | `SQL_ERROR`/`HYC00` (not `SQL_NEED_DATA`), no frame | no |

## Expected outcomes

| Call | Return | SQLSTATE | Source |
| --- | --- | --- | --- |
| `SQLBindParameter(kind = 1, 2, or 4, valid arguments)` | `SQL_SUCCESS` | — | implemented kinds |
| `SQLBindParameter(kind = 8, valid arguments)` | `SQL_SUCCESS` | — | the reference defines the kind; bind acceptance |
| `SQLBindParameter(kind = 16, valid arguments)` | `SQL_SUCCESS` | — | the reference defines the kind; bind acceptance |
| `SQLBindParameter(kind = 0, 3, 5, 6, 7, 9, 17, 32, or -1)` | `SQL_ERROR` | `HY105` | not a defined kind |
| `SQLBindParameter(kind = 8, ParameterNumber = 0)` | `SQL_ERROR` | `07009` | the parameter-number check precedes the kind |
| `SQLBindParameter(kind = 8, ValueType = 9999)` | `SQL_ERROR` | `HY003` | the kind is valid; the C type check follows |
| `SQLBindParameter(kind = 8, ParameterType = 9999)` | `SQL_ERROR` | `HY004` | the kind is valid; the SQL type check follows |
| `SQLBindParameter(kind = 8, BufferLength < 0)` | `SQL_ERROR` | `HY090` | the DM rule still applies |
| `SQLBindParameter(kind = 8, ParameterValuePtr null and StrLen_or_IndPtr null)` | `SQL_ERROR` | `HY009` | kind 8 is not `SQL_PARAM_OUTPUT` |
| `SQLBindParameter(kind = 16, ParameterValuePtr null and StrLen_or_IndPtr null)` | `SQL_SUCCESS` | — | the reference discards the output value |
| `SQLBindParameter(kind = 16, ordinary length indicator)` | `SQL_SUCCESS` | — | the indicator is ignored at input |
| `SQLBindParameter(kind = 8, indicator = 9 / SQL_NTS / null)` at `SQLExecute` or `SQLExecDirect` | `SQL_ERROR` | `07007` | an input bound buffer is not allowed for kind 8 |
| `SQLBindParameter(kind = 8, indicator = SQL_NULL_DATA / SQL_DEFAULT_PARAM / SQL_DATA_AT_EXEC / SQL_LEN_DATA_AT_EXEC(len))` at `SQLExecute` or `SQLExecDirect` | `SQL_ERROR` | `HYC00` | the streaming slice is not implemented |
| `SQLBindParameter(kind = 16, any indicator)` at `SQLExecute` or `SQLExecDirect` | `SQL_ERROR` | `HYC00` | the streaming slice is not implemented; kind 16 is not `07007` |
| `SQLExecute`/`SQLExecDirect` with a kind-8 `07007` binding and a DAE input binding | `SQL_ERROR` | `07007` | the `07007` check precedes the DAE path |
| `SQLExecute`/`SQLExecDirect` with a streamed-kind binding | `SQL_ERROR` | `HYC00` | no frame; the prepared state is unchanged |

## Replay plan

- **DriverApi methods needed:** none new. The contract is entirely inside the
  existing `SQLBindParameter`, `SQLExecute`, and `SQLExecDirect`; no entrypoint,
  wire message, wide form, or mock change.
- **Replay test location and scenario filter:** direct SDK tests in
  `test-harness/tests/statement_bind_parameter.rs`; no new `ScenarioDefinition`
  and no `--replay` filter.
- **`PENDING_REPLAY` entries this spec adds or removes:** none added or
  removed. The existing `bind_parameter_streamed_output_kinds` stays in
  `PENDING_REPLAY` (`test-harness/src/function_baseline_replay.rs`) with an
  updated reason: the legacy SQLSRV32 Driver Manager rejects the kinds with
  `HY105` before the driver sees the call, while the host accepts the bind
  (`SQL_SUCCESS`) and reports `HYC00` at execute after the `07007` check. The
  scenario's captured `SQL_ERROR`/`HY105` still fails replay, so the entry
  remains valid. `REQUIRED_SCENARIOS` is unchanged.
- **Classification (existing scenario):** `bind_parameter_streamed_output_kinds`
  in `test-data/expected/function-baselines.json` is `replay: flex`,
  `portability: portable`, and is listed in `REQUIRED_SCENARIOS`
  (`test-harness/src/function_baselines.rs`). Outcome: `PENDING_REPLAY`,
  unchanged, because the capture is the deviation and the host follows the
  reference. No new scenario exists here, so there is no new `replay` /
  `portability` value to classify.
- **Scenario/case outcomes:** the six host-local tests above are red-first on
  the pre-implementation tree (the bind returns `HYC00` today) and must pass
  once the bind acceptance and the execute-time `07007`/`HYC00` checks land.
  The one existing baseline scenario is and remains `PENDING_REPLAY`.
- **Assertions:** a streamed bind asserts `SQL_SUCCESS` and the
  `SQL_DESC_PARAMETER_TYPE` read-back; the `07007` cases assert `SQL_ERROR`,
  the exact first SQLSTATE, and no frame; the `HYC00` cases assert `SQL_ERROR`,
  the exact first SQLSTATE, and no frame; the state case asserts the prepared
  statement still executes after a rebind.
- **Mock observability:** the mock's report file proves no frame is sent for a
  bind or a rejected execute.
- **Validation:** `cargo test -p flex-odbc-test-harness --test
  statement_bind_parameter -- --test-threads=1` (PowerShell).

## Resolved decisions

- **(a) Bind acceptance, not `HYC00` at bind.** The reference defines
  `SQL_PARAM_INPUT_OUTPUT_STREAM` (8) and `SQL_PARAM_OUTPUT_STREAM` (16) as
  valid `InputOutputType` values; `HY105` is for an invalid value. The host
  accepts both at bind and records the kind. The earlier fixture's
  `HYC00`-at-bind posture is superseded.
- **(b) `07007` is an execute-time rule, not a bind-time rule.** The
  `SQLBindParameter` SQLSTATE table has no `07007` row; the `SQLExecute` and
  `SQLExecDirect` tables do. The host enforces it at execute time. The
  reference's `07007` row has a typo naming `SQL_PARAM_INPUT_OUTPUT`; the rule
  applies to `SQL_PARAM_INPUT_OUTPUT_STREAM`, as the row's first sentence and
  the `InputOutputType` rules state.
- **(c) Kind 16 ignores its indicator at input.** The reference says
  `SQL_PARAM_OUTPUT_STREAM`'s `StrLen_or_IndPtr` is ignored at input and both
  null pointers discard the output value. Kind 16 is therefore never `07007`;
  it reaches the `HYC00` boundary with any indicator.
- **(d) The partial boundary is `HYC00` at execute after `07007`.** The full
  streaming slice is too large for this PR; after the `07007` check, a
  streamed-kind binding returns `SQL_ERROR`/`HYC00` before any frame and before
  the DAE `SQL_NEED_DATA` path. This is a defined optional feature this driver
  does not implement yet, not an invalid argument.
- **(e) The remaining streaming slice is deferred.** The
  `SQL_PARAM_DATA_AVAILABLE` state machine, `SQLGetData` on parameters, the
  `SQLParamData` token, `SQLMoreResults` for streamed output, and deferred
  bound output write-back are recorded in `docs/deferred/open.md`
  (`DEF-2026-12-02-output-parameters-and-data-at-execution`).
- **(f) No new capture.** The capture tool's legacy Driver Manager rejects the
  streamed kinds with `HY105` before the driver sees the call, so it cannot
  exercise the new host behavior. The reference is the sole oracle; the
  existing capture stays `PENDING_REPLAY`.

## Conflicts / pending

- **Capture deviation (recorded, not open).** `bind_parameter_streamed_output_kinds`
  binds parameter 1 as kind 8 and parameter 2 as kind 16 with
  `SQL_C_CHAR`/`SQL_VARCHAR`(20) and indicator -2; the legacy SQLSRV32 Driver
  Manager returns `SQL_ERROR`/`HY105` "Invalid parameter type" before the driver
  sees the call, whereas the reference defines the kinds and the host accepts
  the bind (`SQL_SUCCESS`) and reports `HYC00` at execute. The deviation is
  recorded in `docs/deferred/archive/2026-12.md`, the scenario is
  `PENDING_REPLAY` in `test-harness/src/function_baseline_replay.rs`, and it is
  required in `test-harness/src/function_baselines.rs`. This fixture changes
  none of the baseline files or `REQUIRED_SCENARIOS`.
- **No new capture.** The capture tool's legacy Driver Manager cannot drive the
  streamed kinds, so this fixture adds no scenario, baseline,
  `REQUIRED_SCENARIOS`, or `PENDING_REPLAY` entry; the reference is the sole
  oracle for the host contract.
- **`.claude/rules/odbc-behavior.md` needs a wording update (not edited).** Its
  `SQLBindParameter` bullet still says the streamed kinds are "defined but
  unsupported (`HYC00`)". The host now accepts them at bind and returns `HYC00`
  at execute after the `07007` check. The lane cannot write `.claude/`; the
  architect/operator should update the bullet.
- **Parent spec updated.** The stale streamed-kind lines in
  `docs/test-specs/phase-3/sql-bind-parameter.md` are updated in this fixture
  (the earlier self-contained note is superseded).
