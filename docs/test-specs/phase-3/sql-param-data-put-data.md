# SQLParamData / SQLPutData (Phase 3)

## Reference

- SQLParamData:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlparamdata-function?view=sql-server-ver17
- SQLPutData:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlputdata-function?view=sql-server-ver17
- SQLBindParameter ("Passing Parameter Values"):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17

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

## Scope of this slice

Data-at-execution input parameters, host-side. The reference values decide the
behavior and SQLSTATEs; the SQL Server capture (SQLSRV32 / driver 10.00.26100)
is the oracle only for the returns and states the reference leaves
driver-defined.

- **Wire shape unchanged.** No new proto message or frame. The host collects
  each data-at-execution parameter's chunks and snapshots the assembled values
  into the existing `ExecDirectRequest.parameters` / `ExecuteRequest.parameters`
  `repeated Parameter` when the final `SQLParamData` triggers execution.
  `SQLParamData` and `SQLPutData` are host-local state transitions until then;
  only the final call sends a request.
- **ANSI only.** `SQLParamData(SQLHSTMT, SQLPOINTER*)` and
  `SQLPutData(SQLHSTMT, SQLPOINTER, SQLLEN)`. The reference defines no wide
  form.
- **Entering SQL_NEED_DATA.** `SQLExecDirect`/`SQLExecute` validates its
  bindings as today; when any bound input parameter carries the
  `SQL_DATA_AT_EXEC` (-2) or `SQL_LEN_DATA_AT_EXEC(length)` (-100 - length)
  indicator, the call returns `SQL_NEED_DATA` (99) without sending a request.
- **Gated entrypoints.** While the sequence is open, `SQLExecDirect`,
  `SQLExecute`, `SQLPrepare`, `SQLFetch`, `SQLGetData`, `SQLBindParameter`,
  `SQLSetStmtAttr`, `SQLCloseCursor`, and `SQLFreeHandle(SQL_HANDLE_STMT)` are
  `SQL_ERROR`/`HY010`; the free leaves the handle valid so the sequence can
  continue or be cancelled. `SQLParamData`, `SQLPutData`, and `SQLCancel`
  remain available. The phase-10 call-lifetime spec freezes the matrix.
- **Token order.** `SQLParamData` reports, in the *ValuePtrPtr* output, the
  bound `ParameterValuePtr` token for each data-at-execution parameter in
  ascending parameter-number order.
- **Assembly and execution.** `SQLPutData` appends the chunk for the current
  parameter. Character C data may be sent in several chunks; a fixed-width C
  type may be sent only once (HY019 otherwise). The `SQLParamData` call after
  the last chunk of the last parameter assembles every data-at-execution value
  into the parameter snapshot, executes through the existing
  `exec_direct`/`execute` request, and returns the execution code.
- **Completion codes.** The final `SQLParamData` returns `SQL_SUCCESS` or
  `SQL_SUCCESS_WITH_INFO` on successful execution, the execution SQLSTATE on a
  failed execute, and `SQL_NO_DATA` for a searched update/delete that affected
  no rows (reference, verbatim above).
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
| `param_data_null_value_ptr` | flex / dm | not replayed (DM output-pointer screening); reference gap recorded in `docs/deferred.md` |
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
  the host follows (docs/deferred.md)". The host returns `HY020`; the scenario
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

## Conflicts / pending

- **Null `ValuePtrPtr` — reference gap (flex/dm).** The SQLParamData page's
  SQLSTATE table does not name a null `ValuePtrPtr`; the general ODBC output-
  pointer rule makes it `HY009`. The SQLSRV32 capture returns `SQL_NEED_DATA`
  for `param_data_null_value_ptr`. Because the page is silent, this is a
  reference gap, not a contradiction; the scenario is flex/dm and is not
  replayed. Recorded in `docs/deferred.md`.
- **`SQL_NULL_DATA` then data — capture contradiction (flex/portable).**
  SQLPutData defines `HY020` when `SQLPutData` is called more than once since
  `SQL_NEED_DATA` and one call carried `SQL_NULL_DATA`. SQLSRV32 returns
  `SQL_NEED_DATA` for the second call. The reference decides, so the host
  returns `HY020`; `put_data_null_then_data` is explicit `PENDING_REPLAY` and
  recorded in `docs/deferred.md`. No other scenario is affected.
- **Reference/spec silent on the token lifetime.** The page says the final
  `SQLParamData` leaves `*ValuePtrPtr` undefined; the scenarios assert a token
  only on the `SQL_NEED_DATA` calls, never on the final call.
