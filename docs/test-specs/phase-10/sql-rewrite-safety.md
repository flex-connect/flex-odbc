# SQL rewrite safety (Phase 10, host-local SQL normalizer)

> **Superseded for bracket handling by ADR 0043:** the scanner no longer
> recognizes bracketed identifiers; `[` is ordinary text for every profile and
> the bracket-context rules below record the original design.

Plan task: `10-sql-rewrite-safety`. This slice is host-local SQL normalizer
safety, not a new ODBC entrypoint. It has no SQL Server capture: it adds no
baseline scenario and changes no `test-data/expected/function-baselines.json`,
`query-baselines.json`, `REQUIRED_SCENARIOS`, the golden replay set, or
`PENDING_REPLAY`. The baseline tool is not run. The only fixture file it edits
is the hand-authored `test-data/expected/sql-normalization.json`.

The task has four parts:

1. **Bracket context (G6-15, absorbs the held `10-normalizer-bracket-context`).**
   A `[` starts a bracketed identifier only where a delimited identifier can
   appear; otherwise it is a subscript and passes through unchanged.
2. **Depth cap and O(n) rescans (G6-14).** `MAX_ESCAPE_DEPTH` (64) with
   pass-through when exceeded, one O(n) brace/paren match table, no
   `scan_units(content)` rescan in `map_escape`, an unterminated-`COUNT_BIG(`
   guard, a 10,000-nesting regression, an unterminated-`{fn` timing bound, and
   a `sql_normalize` fuzz target.
3. **Normalize once and stop losing wide-path code units (G6-16).** ANSI
   entrypoints decode `CP_ACP` once with `MB_ERR_INVALID_CHARS` and post
   `SQL_ERROR`/`22018` on invalid input; wide wire entrypoints reject a lone
   surrogate with `SQL_ERROR`/`22018`; `SQLNativeSqlW` stays host-local and
   preserves lone surrogates.
4. **TOP rewrite disqualifiers (G6-18).** A top-level `OFFSET`, `FETCH`,
   `LIMIT`, or second top-level `TOP` disqualifies the `TOP` rewrite.

Methods are named after the ODBC entrypoint without the `SQL` prefix:
`exec_direct`, `exec_direct_w`, `prepare`, `prepare_w`, `native_sql`,
`native_sql_w`. The normalizer's own entrypoints are `normalize_units` (wide
`[u16]`) and the ANSI `String`-returning normalizer (the coder chooses its
name; the existing `normalize_ansi` is replaced or supplemented).

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprepare-function?view=sql-server-ver17

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### SQLNativeSql

**Summary.** SQLNativeSql returns the SQL string as modified by the driver.
SQLNativeSql does not execute the SQL statement.

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE

| SQLSTATE | Error | Description |
|---|---|---|
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | The buffer *OutStatementText was not large enough to return the entire SQL string, so the SQL string was truncated. The length of the untruncated SQL string is returned in *TextLength2Ptr. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08003 | Connection not open | The ConnectionHandle was not in a connected state. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22007 | Invalid datetime format | *InStatementText contained an escape clause with an invalid date, time, or timestamp value. |
| 24000 | Invalid cursor state | The cursor referred to in the statement was positioned before the start of the result set or after the end of the result set. This error may not be returned by a driver having a native DBMS cursor implementation. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by SQLGetDiagRec in the *MessageText buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY009 | Invalid use of null pointer | (DM) *InStatementText was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the ConnectionHandle and was still executing when this function was called. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The argument TextLength1 was less than 0, but not equal to SQL_NTS. |
|  |  | (DM) The argument BufferLength was less than 0 and the argument OutStatementText was not a null pointer. |
| HY109 | Invalid cursor position | The current row of the cursor had been deleted or had not been fetched. This error may not be returned by a driver having a native DBMS cursor implementation. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through SQLSetConnectAttr, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the ConnectionHandle does not support the function. |

#### Argument rules

- *ConnectionHandle* [Input] Connection handle.
- *InStatementText* [Input] SQL text string to be translated.
- *TextLength1* [Input] Length in characters of *InStatementText text string.
- *OutStatementText* [Output] Pointer to a buffer in which to return the translated SQL string.
- If *OutStatementText* is NULL, *TextLength2Ptr* will still return the total number of characters (excluding the null-termination character for character data) available to return in the buffer pointed to by *OutStatementText*.
- *BufferLength* [Input] Number of characters in the *OutStatementText buffer. Past versions of this documentation mistakenly implied that this count of characters must be even if the value returned in *InStatementText is a Unicode string (when calling **SQLNativeSqlW**). There is no such a restriction. For optimal interoperability, driver writers should expect any count of characters to be passed to this function, while application writers are recommended to always use an even count.
- *TextLength2Ptr* [Output] Pointer to a buffer in which to return the total number of characters (excluding null-termination) available to return in *OutStatementText. If the number of characters available to return is greater than or equal to *BufferLength, the translated SQL string in *OutStatementText is truncated to *BufferLength minus the length of a null-termination character.

### SQLExecDirect

**Summary.** SQLExecDirect executes a preparable statement, using the current
values of the parameter marker variables if any parameters exist in the
statement. SQLExecDirect is the fastest way to submit a SQL statement for
one-time execution.

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NEED_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, SQL_NO_DATA, SQL_INVALID_HANDLE, or SQL_PARAM_DATA_AVAILABLE.

#### SQLSTATE

| SQLSTATE | Error | Description |
|---|---|---|
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01001 | Cursor operation conflict | *StatementText contained a positioned update or delete statement, and no rows or more than one row were updated or deleted. (For more information about updates to more than one row, see the description of the SQL_ATTR_SIMULATE_CURSOR *Attribute* in **SQLSetStmtAttr**.) (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01003 | NULL value eliminated in set function | The argument *StatementText contained a set function (such as **AVG**, **MAX**, **MIN**, and so on), but not the **COUNT** set function, and NULL argument values were eliminated before the function was applied. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | String or binary data returned for an input/output or output parameter resulted in the truncation of nonblank character or non-NULL binary data. If it was a string value, it was right-truncated. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01006 | Privilege not revoked | *StatementText contained a **REVOKE** statement, and the user did not have the specified privilege. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01007 | Privilege not granted | *StatementText was a **GRANT** statement, and the user could not be granted the specified privilege. |
| 01S02 | Option value changed | A specified statement attribute was invalid because of implementation working conditions, so a similar value was temporarily substituted. (**SQLGetStmtAttr** can be called to determine what the temporarily substituted value is.) The substitute value is valid for the *StatementHandle until the cursor is closed, at which point the statement attribute reverts to its previous value. The statement attributes that can be changed are: SQL_ ATTR_CONCURRENCY SQL_ ATTR_CURSOR_TYPE SQL_ ATTR_KEYSET_SIZE SQL_ ATTR_MAX_LENGTH SQL_ ATTR_MAX_ROWS SQL_ ATTR_QUERY_TIMEOUT SQL_ ATTR_SIMULATE_CURSOR (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S07 | Fractional truncation | The data returned for an input/output or output parameter was truncated such that the fractional part of a numeric data type was truncated or the fractional portion of the time component of a time, timestamp, or interval data type was truncated. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07002 | COUNT field incorrect | The number of parameters specified in **SQLBindParameter** was less than the number of parameters in the SQL statement contained in *StatementText.**SQLBindParameter** was called with *ParameterValuePtr* set to a null pointer, *StrLen_or_IndPtr* not set to SQL_NULL_DATA or SQL_DATA_AT_EXEC, and *InputOutputType* not set to SQL_PARAM_OUTPUT, so that the number of parameters specified in **SQLBindParameter** was greater than the number of parameters in the SQL statement contained in *StatementText. |
| 07006 | Restricted data type attribute violation | The data value identified by the *ValueType* argument in **SQLBindParameter** for the bound parameter could not be converted to the data type identified by the *ParameterType* argument in **SQLBindParameter**. The data value returned for a parameter bound as SQL_PARAM_INPUT_OUTPUT or SQL_PARAM_OUTPUT could not be converted to the data type identified by the *ValueType* argument in **SQLBindParameter**. (If the data values for one or more rows could not be converted but one or more rows were successfully returned, this function returns SQL_SUCCESS_WITH_INFO.) |
| 07007 | Restricted parameter value violation | The parameter type SQL_PARAM_INPUT_OUTPUT_STREAM is only used for a parameter that sends and receives data in parts. An input bound buffer is not allowed for this parameter type. This error will occur when the parameter type is SQL_PARAM_INPUT_OUTPUT, and when the *StrLen_or_IndPtr* specified in **SQLBindParameter** is not equal to SQL_NULL_DATA, SQL_DEFAULT_PARAM, SQL_LEN_DATA_AT_EXEC(len), or SQL_DATA_AT_EXEC. |
| 07S01 | Invalid use of default parameter | A parameter value, set with **SQLBindParameter**, was SQL_DEFAULT_PARAM, and the corresponding parameter did not have a default value. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 21S01 | Insert value list does not match column list | *StatementText contained an **INSERT** statement, and the number of values to be inserted did not match the degree of the derived table. |
| 21S02 | Degree of derived table does not match column list | *StatementText contained a **CREATE VIEW** statement, and the unqualified column list (the number of columns specified for the view in the *column-identifier* arguments of the SQL statement) contained more names than the number of columns in the derived table defined by the *query-specification* argument of the SQL statement. |
| 22001 | String data, right truncation | The assignment of a character or binary value to a column resulted in the truncation of nonblank character data or non-null binary data. |
| 22002 | Indicator variable required but not supplied | NULL data was bound to an output parameter whose *StrLen_or_IndPtr* set by **SQLBindParameter** was a null pointer. |
| 22003 | Numeric value out of range | *StatementText contained a SQL statement that contained a bound numeric parameter or literal, and the value caused the whole (as opposed to fractional) part of the number to be truncated when assigned to the associated table column. Returning a numeric value (as numeric or string) for one or more input/output or output parameters would have caused the whole (as opposed to fractional) part of the number to be truncated. |
| 22007 | Invalid datetime format | *StatementText contained a SQL statement that contained a date, time, or timestamp structure as a bound parameter, and the parameter was, respectively, an invalid date, time, or timestamp. An input/output or output parameter was bound to a date, time, or timestamp C structure, and a value in the returned parameter was, respectively, an invalid date, time, or timestamp. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 22008 | Datetime field overflow | *StatementText contained a SQL statement that contained a datetime expression that, when computed, resulted in a date, time, or timestamp structure that was invalid. A datetime expression computed for an input/output or output parameter resulted in a date, time, or timestamp C structure that was invalid. |
| 22012 | Division by zero | *StatementText contained a SQL statement that contained an arithmetic expression that caused division by zero. An arithmetic expression calculated for an input/output or output parameter resulted in division by zero. |
| 22015 | Interval field overflow | *StatementText contained an exact numeric or interval parameter that, when converted to an interval SQL data type, caused a loss of significant digits.**StatementText contained an interval parameter with more than one field that, when converted to a numeric data type in a column, had no representation in the numeric data type.**StatementText contained parameter data that was assigned to an interval SQL type, and there was no representation of the value of the C type in the interval SQL type. Assigning an input/output or output parameter that was an exact numeric or interval SQL type to an interval C type caused a loss of significant digits. When an input/output or output parameter was assigned to an interval C structure, there was no representation of the data in the interval data structure. |
| 22018 | Invalid character value for cast specification | *StatementText contained a C type that was an exact or approximate numeric, a datetime, or an interval data type; the SQL type of the column was a character data type; and the value in the column was not a valid literal of the bound C type. When an input/output or output parameter was returned, the SQL type was an exact or approximate numeric, a datetime, or an interval data type; the C type was SQL_C_CHAR; and the value in the column was not a valid literal of the bound SQL type. |
| 22019 | Invalid escape character | *StatementText contained a SQL statement that contained a **LIKE** predicate with an **ESCAPE** in the **WHERE** clause, and the length of the escape character following **ESCAPE** was not equal to 1. |
| 22025 | Invalid escape sequence | *StatementText contained a SQL statement that contained "**LIKE***pattern value***ESCAPE***escape character*" in the **WHERE** clause, and the character following the escape character in the pattern value was not one of "%" or "_". |
| 23000 | Integrity constraint violation | *StatementText contained a SQL statement that contained a parameter or literal. The parameter value was NULL for a column defined as NOT NULL in the associated table column, a duplicate value was supplied for a column constrained to contain only unique values, or some other integrity constraint was violated. |
| 24000 | Invalid cursor state | A cursor was positioned on the *StatementHandle by **SQLFetch** or **SQLFetchScroll**. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL_NO_DATA, and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL_NO_DATA. A cursor was open but not positioned on the *StatementHandle. *StatementText contained a positioned update or delete statement, and the cursor was positioned before the start of the result set or after the end of the result set. |
| 34000 | Invalid cursor name | *StatementText contained a positioned update or delete statement, and the cursor referenced by the statement being executed was not open. |
| 3D000 | Invalid catalog name | The catalog name specified in *StatementText was invalid. |
| 3F000 | Invalid schema name | The schema name specified in *StatementText was invalid. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| 42000 | Syntax error or access violation | *StatementText contained a SQL statement that was not preparable or contained a syntax error. The user did not have permission to execute the SQL statement contained in *StatementText. |
| 42S01 | Base table or view already exists | *StatementText contained a **CREATE TABLE** or **CREATE VIEW** statement, and the table name or view name specified already exists. |
| 42S02 | Base table or view not found | *StatementText contained a **DROP TABLE** or a **DROP VIEW** statement, and the specified table name or view name did not exist. *StatementText contained an **ALTER TABLE** statement, and the specified table name did not exist. *StatementText contained a **CREATE VIEW** statement, and a table name or view name defined by the query specification did not exist. *StatementText contained a **CREATE INDEX** statement, and the specified table name did not exist. *StatementText contained a **GRANT** or **REVOKE** statement, and the specified table name or view name did not exist. *StatementText contained a **SELECT** statement, and a specified table name or view name did not exist. *StatementText contained a **DELETE**, **INSERT**, or **UPDATE** statement, and the specified table name did not exist. *StatementText contained a **CREATE TABLE** statement, and a table specified in a constraint (referencing a table other than the one being created) did not exist. *StatementText contained a **CREATE SCHEMA** statement, and a specified table name or view name did not exist. |
| 42S11 | Index already exists | *StatementText contained a **CREATE INDEX** statement, and the specified index name already existed. *StatementText contained a **CREATE SCHEMA** statement, and the specified index name already existed. |
| 42S12 | Index not found | *StatementText contained a **DROP INDEX** statement, and the specified index name did not exist. |
| 42S21 | Column already exists | *StatementText contained an **ALTER TABLE** statement, and the column specified in the **ADD** clause is not unique or identifies an existing column in the base table. |
| 42S22 | Column not found | *StatementText contained a **CREATE INDEX** statement, and one or more of the column names specified in the column list did not exist. *StatementText contained a **GRANT** or **REVOKE** statement, and a specified column name did not exist. *StatementText contained a **SELECT**, **DELETE**, **INSERT**, or **UPDATE** statement, and a specified column name did not exist. *StatementText contained a **CREATE TABLE** statement, and a column specified in the column list did not exist. |
| 44000 | WITH CHECK OPTION violation | The argument *StatementText contained an **INSERT** statement performed on a viewed table or a table derived from the viewed table that was created by specifying **WITH CHECK OPTION**, so that one or more rows affected by the **INSERT** statement will no longer be present in the viewed table. The argument *StatementText contained an **UPDATE** statement performed on a viewed table or a table derived from the viewed table that was created by specifying **WITH CHECK OPTION**, so that one or more rows affected by the **UPDATE** statement will no longer be present in the viewed table. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *MessageText buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle. Then the function was called again on the *StatementHandle. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | (DM) *StatementText was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle. This asynchronous function was still executing when the **SQLExecDirect** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The argument *TextLength* was less than or equal to 0 but not equal to SQL_NTS. A parameter value, set with **SQLBindParameter**, was a null pointer, and the parameter length value was not 0, SQL_NULL_DATA, SQL_DATA_AT_EXEC, SQL_DEFAULT_PARAM, or less than or equal to SQL_LEN_DATA_AT_EXEC_OFFSET. A parameter value, set with **SQLBindParameter**, was not a null pointer; the C data type was SQL_C_BINARY or SQL_C_CHAR; and the parameter length value was less than 0 but was not SQL_NTS, SQL_NULL_DATA, SQL_DATA_AT_EXEC, SQL_DEFAULT_PARAM, or less than or equal to SQL_LEN_DATA_AT_EXEC_OFFSET. A parameter length value bound by **SQLBindParameter** was set to SQL_DATA_AT_EXEC; the SQL type was either SQL_LONGVARCHAR, SQL_LONGVARBINARY, or a long data source-specific data type; and the SQL_NEED_LONG_DATA_LEN information type in **SQLGetInfo** was "Y". |
| HY105 | Invalid parameter type | The value specified for the argument *InputOutputType* in **SQLBindParameter** was SQL_PARAM_OUTPUT, and the parameter was an input parameter. |
| HY109 | Invalid cursor position | *StatementText contained a positioned update or delete statement, and the cursor was positioned (by **SQLSetPos** or **SQLFetchScroll**) on a row that had been deleted or could not be fetched. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
| HYC00 | Optional feature not implemented | The combination of the current settings of the SQL_ATTR_CONCURRENCY and SQL_ATTR_CURSOR_TYPE statement attributes was not supported by the driver or data source. The SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_VARIABLE, and the SQL_ATTR_CURSOR_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL_ATTR_QUERY_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

#### Argument rules

- *StatementHandle* [Input] Statement handle.
- *StatementText* [Input] SQL statement to be executed.
- *TextLength* [Input] Length of *StatementText in characters.

### SQLPrepare

**Summary.** SQLPrepare prepares a SQL string for execution.

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or
SQL_INVALID_HANDLE.

#### SQLSTATE

| SQLSTATE | Error | Description |
|---|---|---|
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S02 | Option value changed | A specified statement attribute was invalid because of implementation working conditions, so a similar value was temporarily substituted. (**SQLGetStmtAttr** can be called to determine what the temporarily substituted value is.) The substitute value is valid for the *StatementHandle until the cursor is closed. The statement attributes that can be changed are: SQL_ATTR_CONCURRENCY SQL_ATTR_CURSOR_TYPE SQL_ATTR_KEYSET_SIZE SQL_ATTR_MAX_LENGTH SQL_ATTR_MAX_ROWS SQL_ATTR_QUERY_TIMEOUT SQL_ATTR_SIMULATE_CURSOR (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 21S01 | Insert value list does not match column list | *StatementText contained an **INSERT** statement, and the number of values to be inserted did not match the degree of the derived table. |
| 21S02 | Degree of derived table does not match column list | *StatementText contained a **CREATE VIEW** statement, and the number of names specified is not the same degree as the derived table defined by the query specification. |
| 22018 | Invalid character value for cast specification | *StatementText contained a SQL statement that contained a literal or parameter, and the value was incompatible with the data type of the associated table column. |
| 22019 | Invalid escape character | The argument *StatementText contained a **LIKE** predicate with an **ESCAPE** in the **WHERE** clause, and the length of the escape character following **ESCAPE** was not equal to 1. |
| 22025 | Invalid escape sequence | The argument *StatementText contained "**LIKE***pattern value***ESCAPE***escape character*" in the **WHERE** clause, and the character following the escape character in the pattern value was neither "%" nor "_". |
| 24000 | Invalid cursor state | (DM) A cursor was open on the *StatementHandle, and **SQLFetch** or **SQLFetchScroll** had been called. A cursor was open on the *StatementHandle, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 34000 | Invalid cursor name | *StatementText contained a positioned **DELETE** or a positioned **UPDATE**, and the cursor referenced by the statement being prepared was not open. |
| 3D000 | Invalid catalog name | The catalog name specified in *StatementText was invalid. |
| 3F000 | Invalid schema name | The schema name specified in *StatementText was invalid. |
| 42000 | Syntax error or access violation | *StatementText contained a SQL statement that was not preparable or contained a syntax error. *StatementText contained a statement for which the user did not have the required privileges. |
| 42S01 | Base table or view already exists | *StatementText contained a **CREATE TABLE** or **CREATE VIEW** statement, and the table name or view name specified already exists. |
| 42S02 | Base table or view not found | *StatementText contained a **DROP TABLE** or a **DROP VIEW** statement, and the specified table name or view name did not exist. *StatementText contained an **ALTER TABLE** statement, and the specified table name did not exist. *StatementText contained a **CREATE VIEW** statement, and a table name or view name defined by the query specification did not exist. *StatementText contained a **CREATE INDEX** statement, and the specified table name did not exist. *StatementText contained a **GRANT** or **REVOKE** statement, and the specified table name or view name did not exist. *StatementText contained a **SELECT** statement, and a specified table name or view name did not exist. *StatementText contained a **DELETE**, **INSERT**, or **UPDATE** statement, and the specified table name did not exist. *StatementText contained a **CREATE TABLE** statement, and a table specified in a constraint (referencing a table other than the one being created) did not exist. *StatementText contained a **CREATE SCHEMA** statement, and a specified table name or view name did not exist. |
| 42S11 | Index already exists | *StatementText contained a **CREATE INDEX** statement, and the specified index name already existed. *StatementText contained a **CREATE SCHEMA** statement, and the specified index name already existed. |
| 42S12 | Index not found | *StatementText contained a **DROP INDEX** statement, and the specified index name did not exist. |
| 42S21 | Column already exists | *StatementText contained an **ALTER TABLE** statement, and the column specified in the **ADD** clause is not unique or identifies an existing column in the base table. |
| 42S22 | Column not found | *StatementText contained a **CREATE INDEX** statement, and one or more of the column names specified in the column list did not exist. *StatementText contained a **GRANT** or **REVOKE** statement, and a specified column name did not exist. *StatementText contained a **SELECT**, **DELETE**, **INSERT**, or **UPDATE** statement, and a specified column name did not exist. *StatementText contained a **CREATE TABLE** statement, and a column specified in the column list did not exist. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *MessageText buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle, and then the function was called again on the *StatementHandle. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | (DM) *StatementText was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle. This asynchronous function was still executing when the **SQLPrepare** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The argument *TextLength* was less than or equal to 0 but not equal to SQL_NTS. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
| HYC00 | Optional feature not implemented | The concurrency setting was invalid for the type of cursor defined. The SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_VARIABLE, and the SQL_ATTR_CURSOR_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL_ATTR_QUERY_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

#### Argument rules

- *StatementHandle* [Input] Statement handle.
- *StatementText* [Input] SQL text string.
- *TextLength* [Input] Length of *StatementText in characters.

### Reference silence on statement-text encoding

The reference does not define a SQLSTATE for invalid statement-text encoding.
The `22018` rows in the SQLExecDirect and SQLPrepare tables describe parameter
conversion, not statement text; SQLNativeSql has no `22018` row. The host
therefore chooses `SQL_ERROR`/`22018` for an invalid `CP_ACP` byte sequence in
an ANSI SQL entrypoint and for a lone surrogate in a wide wire entrypoint
(`SQLExecDirectW`, `SQLPrepareW`). This is a host decision, recorded below.

## Host decisions

1. **Invalid statement-text encoding is `22018`.** The reference is silent (see
   above). `exec_direct`, `prepare`, and `native_sql` decode `CP_ACP` strictly
   with `MB_ERR_INVALID_CHARS`; an invalid byte sequence is `SQL_ERROR`/`22018`
   with no request. `exec_direct_w` and `prepare_w` normalize the `[u16]` units
   and convert with `String::from_utf16`; a lone surrogate is
   `SQL_ERROR`/`22018` with no request, not a silent U+FFFD. `native_sql_w`
   stays host-local and preserves lone surrogates (returns units). The
   statement state is unchanged on the error; `native_sql` writes neither
   `OutStatementText` nor `TextLength2Ptr`.
2. **Bracket context.** A `[` starts a bracketed identifier only when the
   immediately preceding code unit is start-of-input, whitespace (space, tab,
   CR, LF), or one of `( , . ; + - * / % = < > ! & | ^ ~ { } :`; otherwise it is
   a subscript and passes through unchanged. This is a conservative host rule;
   the reference does not define bracket identifiers (they are T-SQL).
3. **Depth cap.** `MAX_ESCAPE_DEPTH = 64`. The outermost 64 nested recursive
   rewrites apply; the 65th and deeper pass through verbatim (the whole
   original span, no inner normalization). This is a host safety bound; the
   reference leaves the transformation to the driver.
4. **TOP disqualifiers.** The `TOP` rewrite is disqualified by a top-level
   `OFFSET`, `FETCH`, `LIMIT`, or a second top-level `TOP` (conservative
   case-insensitive word match), in addition to the existing `;`, set-operator,
   `OPTION`, `FOR`, and trailing line-comment disqualifiers. `TOP` has no ODBC
   reference entry; ADR 0017 §3 is the sole normative source.
5. **No dialect profile.** Per ADR 0017 §§1-3 and §7, normalization is
   unconditional; there is no dialect profile, driver key, or `original_query`
   field; no dollar-quote/backslash lexing; PG/MySQL constructs are outside the
   ODBC-only corpus.

## Part 1 — Bracket context (G6-15)

### Normative rule

`scan_units` starts a `BracketIdentifier` at a `[` only when the immediately
preceding code unit is:

- start-of-input;
- whitespace: space (`0x20`), tab (`0x09`), CR (`0x0D`), or LF (`0x0A`); or
- one of `( , . ; + - * / % = < > ! & | ^ ~ { } :`.

Otherwise the `[` is a subscript and is ordinary text: it passes through
unchanged, and the scanner does not treat the matching `]` as a bracket
identifier terminator. In particular, a `[` preceded by an identifier
character, a digit, `_`, `]`, `)`, `'`, `"`, `?`, `#`, or a non-ASCII unit is a
subscript. `starts_construct` uses the same context check, so the scanner's
ordinary-text run does not stop at a subscript `[`.

The rule is conservative: it never rewrites a subscript, and it keeps every
existing golden (`[ident]`, `{fn UCASE([a])}`, `SELECT [col] FROM [t]`,
`SELECT [a], ARRAY[1,2] FROM [t]`, etc.). A bracketed identifier that is
unterminated still passes through unchanged.

### Golden cases

Appended to `test-data/expected/sql-normalization.json` without modifying
existing entries:

- `engine.cases`:
  - `bracket_subscript_array_literal` - `SELECT ARRAY[1,2] FROM t` ↦ same.
  - `bracket_subscript_index` - `SELECT arr[1] FROM t` ↦ same.
  - `bracket_subscript_string_key` - `SELECT m['k'] FROM t` ↦ same.
  - `bracket_subscript_nested` - `SELECT ARRAY[arr[1]] FROM t` ↦ same.
  - `bracket_identifier_and_subscript` - `SELECT [a], ARRAY[1,2] FROM [t]` ↦ `SELECT "a", ARRAY[1,2] FROM "t"`.
- `mappings.cases`:
  - `top_bracket_and_subscript_compose` - `SELECT TOP 3 [a], ARRAY[1,2] FROM [t]` ↦ `SELECT "a", ARRAY[1,2] FROM "t" FETCH FIRST 3 ROWS ONLY`.

### Unit test

- `bracket_identifier_context_boundaries` - for each allowed preceding unit
  (start, space, tab, CR, LF, `(`, `,`, `.`, `;`, `+`, `-`, `*`, `/`, `%`, `=`,
  `<`, `>`, `!`, `&`, `|`, `^`, `~`, `{`, `}`, `:`), `[x]` rewrites to `"x"`;
  for each subscript preceding unit (`a`, `0`, `_`, `]`, `)`, `'`, `"`, `?`,
  `#`, `é`), `[x]` passes through unchanged.

## Part 2 — Depth cap and O(n) rescans (G6-14)

### Normative rule

- **Depth cap.** `MAX_ESCAPE_DEPTH = 64`. `normalize_core` carries a `depth`
  counter starting at 0. A recursive rewrite (`COUNT_BIG`, `{interval}`,
  `{oj}`, generic `{fn}`, `{fn CONVERT}`) is applied only when
  `depth < MAX_ESCAPE_DEPTH`; it recurses with `depth + 1`. When
  `depth >= MAX_ESCAPE_DEPTH`, the construct is passed through verbatim: its
  entire original span (from the opening `{` or the `COUNT_BIG` name through
  its matching `}` or `)`) is copied to the output unchanged, with no inner
  normalization and no further recursion. The enclosing rewrite at depth
  `MAX_ESCAPE_DEPTH - 1` still rewrites around it. Thus the outermost 64 nested
  constructs rewrite and the 65th and deeper are emitted verbatim.
- **O(n) match table.** `normalize_core` builds one brace/paren match table in
  a single pass over the units, skipping preserved constructs (string
  literals, quoted and bracketed identifiers, comments, markers). The table
  maps each `{` to its balanced `}` and each `(` to its balanced `)`, or
  records no match. `escape_span` and `find_matching_paren` are O(1) lookups
  into this table; they never walk to the end on no match.
- **No content rescan.** `map_escape` must not call `scan_units` on the escape
  content; it reuses the outer scan's token list (with indices offset by the
  content start). The `{fn CONVERT}` argument split may reuse the same token
  list or scan the argument slice; the overall normalization must stay linear
  in the statement length for the fixed depth cap.
- **Unterminated `COUNT_BIG(` guard.** `rewrite_count_big` checks the match
  table for the `(` before any other work; an unterminated `COUNT_BIG(` (no
  matching `)`) returns `None` immediately and the text passes through
  unchanged, with no scan past the `(`.
- **Fuzz target.** Add `fuzz/fuzz_targets/sql_normalize.rs` (arbitrary bytes
  decoded as little-endian `u16` pairs, an odd trailing byte ignored, passed to
  `normalize_units`; it must not panic or overflow the stack), wire it into
  `fuzz/Cargo.toml` as `[[bin]] name = "sql_normalize"`, and add a workflow
  step in `.github/workflows/fuzz.yml`:
  `cargo fuzz run sql_normalize -- -max_total_time=120 -rss_limit_mb=2048 -timeout=5`.
  The `-timeout=5` is libFuzzer's per-input timeout.

### Tests

- `deeply_nested_fn_escapes_are_capped_at_max_escape_depth` - input is 10,000
  nested `{fn UCASE(...)}` around `x`. Expected output is `UCASE(` repeated 64
  times, then `{fn UCASE(` repeated 9,936 times, then `x`, then `)}` repeated
  9,936 times, then `)` repeated 64 times. No stack overflow.
- `deeply_nested_count_big_is_capped_at_max_escape_depth` - input is 10,000
  nested `COUNT_BIG(...)` around `x`. Expected output is `CAST(COUNT(` repeated
  64 times, then `COUNT_BIG(` repeated 9,936 times, then `x`, then `)` repeated
  9,936 times, then `) AS BIGINT)` repeated 64 times.
- `unterminated_fn_escape_is_linear_and_unchanged` - input is
  `"{fn UCASE(".repeat(10_000)` with no closing braces; output equals the input
  and the call completes within a generous 5-second bound.
- `unterminated_count_big_is_linear_and_unchanged` - input is
  `"COUNT_BIG(".repeat(10_000)` with no closing parens; output equals the input
  and the call completes within a generous 5-second bound.
- `fuzz_target_sql_normalize` - the fuzz target builds and runs under
  `cargo fuzz`; the workflow step above is the timeout bound.

## Part 3 — Normalize once and stop losing wide-path code units (G6-16)

### Normative rule

- **ANSI wire entrypoints (`exec_direct`, `prepare`).** Decode the validated
  `CP_ACP` bytes once with `MultiByteToWideChar(CP_ACP, MB_ERR_INVALID_CHARS,
  ...)`. On invalid input, post `SQL_ERROR`/`22018` and send no request; the
  statement state is unchanged. Otherwise normalize the decoded `String` (as
  `[u16]` units) and send that `String` directly. Do not re-encode `CP_ACP` and
  decode again. The strict decode runs where `normalize_ansi` runs today: after
  the existing handle, connection, pointer, length, and (for `prepare`) open
  cursor `24000` checks.
- **ANSI `native_sql`.** Decode strictly, normalize, and re-encode `CP_ACP`
  for the output buffer. Invalid input is `SQL_ERROR`/`22018`; write neither
  `OutStatementText` nor `TextLength2Ptr`.
- **Wide wire entrypoints (`exec_direct_w`, `prepare_w`).** Normalize the
  `[u16]` units and convert with `String::from_utf16`. A lone surrogate is
  `SQL_ERROR`/`22018` with no request; the statement state is unchanged. The
  strict conversion runs where `String::from_utf16_lossy` runs today (after the
  existing checks, including the `prepare_w` open-cursor `24000` gate).
- **`native_sql_w`.** Stays host-local and preserves lone surrogates: normalize
  the `[u16]` units and return units; never round-trip through a Rust
  `String`.
- **Platform helper.** Add a strict `CP_ACP` decode helper in
  `sdk/src/platform.rs` using `MB_ERR_INVALID_CHARS`; the existing lossy
  `decode_ansi` stays for non-SQL callers (connection strings, catalog
  filters). The coder chooses the helper's name and return type. The strict
  decode is parameterized by code page internally (a `CP_ACP` wrapper plus a
  code-page-parameterized core) so the unit test can exercise the
  `MB_ERR_INVALID_CHARS` error path with `CP_UTF8` and an invalid byte: on
  CP1252 every byte in `0x80..=0xFF` is defined (the five undefined CP1252
  bytes map to C1 controls), so no invalid `CP_ACP` byte exists on this
  machine.
- **Golden tests.** The existing `engine`/`mappings`/`passthrough` golden tests
  must stay green; their ANSI round-trip helper uses the strict decode and the
  new `String`-returning normalizer.

### Tests

Unit (`sdk/src/platform.rs` and `sdk/src/odbc/sql_normalize/`):

- `strict_decode_rejects_invalid_cp_acp` - the strict decode returns an error
  for an invalid byte sequence (the code-page-parameterized core called with
  `CP_UTF8` and `0xFF`, since CP1252 defines every byte) and the expected
  `String` for a valid non-ASCII `CP_ACP` sequence (`café`).
- `ansi_normalizer_returns_decoded_string` - the ANSI normalizer returns the
  decoded `String` directly for `SELECT [café] FROM t` (single decode, no
  re-encode/decode round trip).

Harness (`test-harness/tests/sql_normalization_passthrough.rs`):

- `exec_direct_rejects_invalid_cp_acp_with_22018` - invalid `CP_ACP` bytes →
  `SQL_ERROR`/`22018`, no request.
- `prepare_rejects_invalid_cp_acp_with_22018` - same for `prepare`.
- `native_sql_rejects_invalid_cp_acp_with_22018` - same for `native_sql`, no
  output written.
- `exec_direct_w_rejects_lone_surrogate_with_22018` - a lone `0xD800` in the
  units → `SQL_ERROR`/`22018`, no request.
- `prepare_w_rejects_lone_surrogate_with_22018` - same for `prepare_w`.
- `native_sql_w_preserves_lone_surrogate` - `native_sql_w` returns
  `SQL_SUCCESS` and preserves `0xD800`; no request.
- `exec_direct_ansi_non_ascii_round_trips` - `CP_ACP` `SELECT café FROM t`
  reaches the mock as UTF-8 `SELECT café FROM t`.

The invalid-`CP_ACP` tests probe the active code page for a byte in
`0x80..=0xFF` that `MultiByteToWideChar(CP_ACP, MB_ERR_INVALID_CHARS, ...)`
rejects; if the active code page defines every byte, the invalid-input
assertion is skipped (the valid non-ASCII round-trip still runs). On CP1252
every byte is defined, so these three harness tests skip on this machine; the
unit test `strict_decode_rejects_invalid_cp_acp` covers the strict-decode error
path through the code-page-parameterized core.

## Part 4 — TOP rewrite disqualifiers (G6-18)

### Normative rule

`top_rewrite` disqualifies the rewrite when the statement already has a
top-level `OFFSET`, `FETCH`, `LIMIT`, or a second top-level `TOP`. The first
`TOP` is the one being rewritten; a conservative case-insensitive word match
at parenthesis depth 0 is acceptable. The existing disqualifiers (`;`,
`UNION`/`EXCEPT`/`INTERSECT`, `OPTION`, `FOR`, and a trailing line comment)
stay. The disqualifier scan skips preserved constructs (string literals,
quoted and bracketed identifiers, comments), so a word inside a literal,
identifier, or comment does not disqualify. A `TOP` inside a nested subquery
(depth > 0) is not top-level and does not disqualify.

`SELECT TOP 5 a FROM t ORDER BY a OFFSET 10 ROWS FETCH NEXT 5 ROWS ONLY`
passes through unchanged.

### Golden cases

Appended to `passthrough.cases` in `test-data/expected/sql-normalization.json`:

- `top_offset_fetch_passthrough` - `SELECT TOP 5 a FROM t ORDER BY a OFFSET 10 ROWS FETCH NEXT 5 ROWS ONLY` ↦ same.
- `top_offset_passthrough` - `SELECT TOP 5 a FROM t ORDER BY a OFFSET 10 ROWS` ↦ same.
- `top_fetch_passthrough` - `SELECT TOP 5 a FROM t FETCH FIRST 5 ROWS ONLY` ↦ same.
- `top_limit_passthrough` - `SELECT TOP 5 a FROM t LIMIT 10` ↦ same.
- `top_second_top_passthrough` - `SELECT TOP 5 a FROM t WHERE top = 1` ↦ same.
- `top_offset_inside_string_literal_rewritten` - `SELECT TOP 5 a FROM t WHERE x = 'OFFSET'` ↦ `SELECT a FROM t WHERE x = 'OFFSET' FETCH FIRST 5 ROWS ONLY`.

### Unit test

- `top_rewrite_disqualifies_offset_fetch_limit_and_second_top` - each
  disqualifier passes through unchanged:
  `SELECT TOP 5 a FROM t ORDER BY a OFFSET 10 ROWS FETCH NEXT 5 ROWS ONLY`,
  `SELECT TOP 5 a FROM t ORDER BY a OFFSET 10 ROWS`,
  `SELECT TOP 5 a FROM t FETCH FIRST 5 ROWS ONLY`,
  `SELECT TOP 5 a FROM t LIMIT 10`,
  `SELECT TOP 5 TOP 3 a FROM t`,
  `SELECT TOP 5 a FROM t WHERE top = 1`.
  Each protected-region or nested case still rewrites:
  `SELECT TOP 5 a FROM t WHERE x = 'OFFSET'`,
  `SELECT TOP 5 a FROM t WHERE x = "LIMIT"`,
  `SELECT TOP 5 a FROM t WHERE x = [FETCH]` (bracket rewrites to `"FETCH"`),
  `SELECT TOP 5 a FROM t WHERE x = 1 /* OFFSET */`,
  `SELECT TOP 5 a FROM t WHERE x = (SELECT TOP 2 b FROM u)`.

## Scenarios

One line per test. Every test is a host-local unit test or a mock-backed SDK
conformance test; none is a `ScenarioDefinition` and none is a capture.

Golden cases (unit, `sdk/src/odbc/sql_normalize/`):

- `bracket_subscript_array_literal` - `ARRAY[1,2]` passes through unchanged.
- `bracket_subscript_index` - `arr[1]` passes through unchanged.
- `bracket_subscript_string_key` - `m['k']` passes through unchanged.
- `bracket_subscript_nested` - `ARRAY[arr[1]]` passes through unchanged.
- `bracket_identifier_and_subscript` - `SELECT [a], ARRAY[1,2] FROM [t]` rewrites `[a]`/`[t]` and leaves `ARRAY[1,2]` alone.
- `top_bracket_and_subscript_compose` - `SELECT TOP 3 [a], ARRAY[1,2] FROM [t]` composes TOP, bracket identifier, and subscript.
- `top_offset_fetch_passthrough` - the OFFSET/FETCH statement passes through unchanged.
- `top_offset_passthrough` - a top-level `OFFSET` disqualifies the rewrite.
- `top_fetch_passthrough` - a top-level `FETCH` disqualifies the rewrite.
- `top_limit_passthrough` - a top-level `LIMIT` disqualifies the rewrite.
- `top_second_top_passthrough` - a second top-level `TOP` word disqualifies the rewrite.
- `top_offset_inside_string_literal_rewritten` - a top-level `OFFSET` inside a string literal does not disqualify.

Unit tests (coder adds):

- `bracket_identifier_context_boundaries` - the allowed preceding units start an identifier; the subscript preceding units do not.
- `deeply_nested_fn_escapes_are_capped_at_max_escape_depth` - 10,000 nested `{fn UCASE(...)}`; outer 64 rewrite, inner verbatim; no stack overflow.
- `deeply_nested_count_big_is_capped_at_max_escape_depth` - 10,000 nested `COUNT_BIG(...)`; outer 64 rewrite, inner verbatim.
- `unterminated_fn_escape_is_linear_and_unchanged` - 10,000 unterminated `{fn UCASE(` openers; output unchanged; elapsed <= 5 s.
- `unterminated_count_big_is_linear_and_unchanged` - 10,000 unterminated `COUNT_BIG(` openers; output unchanged; elapsed <= 5 s.
- `strict_decode_rejects_invalid_cp_acp` - the strict decode rejects an invalid `CP_ACP` byte sequence and decodes a valid non-ASCII sequence.
- `ansi_normalizer_returns_decoded_string` - the ANSI normalizer returns the decoded `String` directly (single decode).
- `top_rewrite_disqualifies_offset_fetch_limit_and_second_top` - each disqualifier, protected-region, and nested case.
- `fuzz_target_sql_normalize` - the fuzz target builds and runs with the workflow timeout.

Harness tests (`test-harness/tests/sql_normalization_passthrough.rs`):

- `exec_direct_passes_bracket_subscripts_through` - `ARRAY[1,2]`, `arr[1]`, `m['k']`, `ARRAY[arr[1]]`, and the mixed `SELECT [a], ARRAY[1,2] FROM [t]` reach the mock as expected.
- `exec_direct_passes_top_disqualifiers_through` - the five TOP disqualifier statements reach the mock unchanged.
- `exec_direct_rejects_invalid_cp_acp_with_22018` - invalid `CP_ACP` bytes → `SQL_ERROR`/`22018`, no request.
- `prepare_rejects_invalid_cp_acp_with_22018` - same for `prepare`.
- `native_sql_rejects_invalid_cp_acp_with_22018` - same for `native_sql`, no output written.
- `exec_direct_w_rejects_lone_surrogate_with_22018` - a lone `0xD800` in the units → `SQL_ERROR`/`22018`, no request.
- `prepare_w_rejects_lone_surrogate_with_22018` - same for `prepare_w`.
- `native_sql_w_preserves_lone_surrogate` - `native_sql_w` returns `SQL_SUCCESS` and preserves `0xD800`; no request.
- `exec_direct_ansi_non_ascii_round_trips` - `CP_ACP` `SELECT café FROM t` reaches the mock as UTF-8 `SELECT café FROM t`.

## Expected outcomes

Every row is a host-local unit test or a mock-backed SDK conformance test.
`n/a` means the field does not apply to a pure unit test. `<D800>` is the
single code unit `0xD800`.

| Call | Return | SQLSTATE | Match |
|---|---|---|---|
| `bracket_subscript_array_literal` (unit) | `SELECT ARRAY[1,2] FROM t` | n/a | exact text |
| `bracket_subscript_index` (unit) | `SELECT arr[1] FROM t` | n/a | exact text |
| `bracket_subscript_string_key` (unit) | `SELECT m['k'] FROM t` | n/a | exact text |
| `bracket_subscript_nested` (unit) | `SELECT ARRAY[arr[1]] FROM t` | n/a | exact text |
| `bracket_identifier_and_subscript` (unit) | `SELECT "a", ARRAY[1,2] FROM "t"` | n/a | exact text |
| `top_bracket_and_subscript_compose` (unit) | `SELECT "a", ARRAY[1,2] FROM "t" FETCH FIRST 3 ROWS ONLY` | n/a | exact text |
| `top_offset_fetch_passthrough` (unit) | input unchanged | n/a | exact text |
| `top_offset_passthrough` (unit) | input unchanged | n/a | exact text |
| `top_fetch_passthrough` (unit) | input unchanged | n/a | exact text |
| `top_limit_passthrough` (unit) | input unchanged | n/a | exact text |
| `top_second_top_passthrough` (unit) | input unchanged | n/a | exact text |
| `top_offset_inside_string_literal_rewritten` (unit) | `SELECT a FROM t WHERE x = 'OFFSET' FETCH FIRST 5 ROWS ONLY` | n/a | exact text |
| `bracket_identifier_context_boundaries` (unit) | allowed units rewrite; subscript units unchanged | n/a | exact text |
| `deeply_nested_fn_escapes_are_capped_at_max_escape_depth` (unit) | outer 64 rewrite, inner 9,936 verbatim | n/a | exact text |
| `deeply_nested_count_big_is_capped_at_max_escape_depth` (unit) | outer 64 rewrite, inner 9,936 verbatim | n/a | exact text |
| `unterminated_fn_escape_is_linear_and_unchanged` (unit) | input unchanged, elapsed <= 5 s | n/a | exact text |
| `unterminated_count_big_is_linear_and_unchanged` (unit) | input unchanged, elapsed <= 5 s | n/a | exact text |
| `strict_decode_rejects_invalid_cp_acp` (unit) | error for invalid bytes; `String` for valid bytes | n/a | exact text |
| `ansi_normalizer_returns_decoded_string` (unit) | `SELECT "café" FROM t` | n/a | exact text |
| `top_rewrite_disqualifies_offset_fetch_limit_and_second_top` (unit) | disqualifiers unchanged; protected/nested rewrite | n/a | exact text |
| `fuzz_target_sql_normalize` (fuzz) | no panic, no stack overflow, within `-timeout=5` | n/a | n/a |
| `exec_direct_passes_bracket_subscripts_through` | `SQL_SUCCESS` | none | exact wire query |
| `exec_direct_passes_top_disqualifiers_through` | `SQL_SUCCESS` | none | exact wire query |
| `exec_direct_rejects_invalid_cp_acp_with_22018` | `SQL_ERROR` | `22018` | no request |
| `prepare_rejects_invalid_cp_acp_with_22018` | `SQL_ERROR` | `22018` | no request |
| `native_sql_rejects_invalid_cp_acp_with_22018` | `SQL_ERROR` | `22018` | no output, no request |
| `exec_direct_w_rejects_lone_surrogate_with_22018` | `SQL_ERROR` | `22018` | no request |
| `prepare_w_rejects_lone_surrogate_with_22018` | `SQL_ERROR` | `22018` | no request |
| `native_sql_w_preserves_lone_surrogate` | `SQL_SUCCESS` | none | exact units, no request |
| `exec_direct_ansi_non_ascii_round_trips` | `SQL_SUCCESS` | none | exact UTF-8 wire query |

## Replay plan

- `DriverApi` methods needed: none beyond the existing harness helpers
  (`alloc_env`, `alloc_connect`, `driver_connect`, `alloc_handle`,
  `exec_direct`, `exec_direct_w`, `prepare`, `SQLPrepareW`, `native_sql`,
  `SQLNativeSqlW`, `get_diag_rec`, `close_cursor`, `diagnostics`). No
  `ScenarioDefinition` is added, so no P/Invoke wrapper or `ScenarioContext`
  change is needed.
- Replay test location and scenario filter: unit tests in
  `sdk/src/odbc/sql_normalize/` and `sdk/src/platform.rs`; SDK conformance in
  `test-harness/tests/sql_normalization_passthrough.rs`. No scenario filter.
  `REQUIRED_SCENARIOS`, the golden `replayable_scenarios_are_the_expected_set`,
  and the `PENDING_REPLAY` table are unchanged. The SQL Server baseline tool is
  not run.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Assertions: exact text equality on the golden cases and the mock report's
  query field; exact return codes and SQLSTATEs; `sidecar.reported()` unchanged
  for the no-request cases; elapsed-time bounds for the unterminated-escape
  tests. `step_matches` is not used.
- Classification: every test is a host-local unit test or a mock-backed SDK
  conformance test, so `replay` and `portability` do not apply (`n/a`). None
  enters `function-baselines.json`; none is captured.
- Outcome for every scenario:
  - RED before implementation, by behavior:
    - Golden cases: `bracket_subscript_array_literal`,
      `bracket_subscript_index`, `bracket_subscript_string_key`,
      `bracket_subscript_nested`, `bracket_identifier_and_subscript`,
      `top_bracket_and_subscript_compose` (the current scanner rewrites the
      subscript `[` as a bracket identifier); `top_offset_fetch_passthrough`,
      `top_offset_passthrough`, `top_fetch_passthrough`,
      `top_limit_passthrough`, `top_second_top_passthrough` (the current
      `top_rewrite` appends a second `FETCH FIRST`).
    - Harness tests: `exec_direct_passes_bracket_subscripts_through`,
      `exec_direct_passes_top_disqualifiers_through`,
      `exec_direct_w_rejects_lone_surrogate_with_22018`,
      `prepare_w_rejects_lone_surrogate_with_22018` (the current wide path
      replaces the surrogate with U+FFFD and sends a request).
    - Coder-added unit tests (red until added):
      `deeply_nested_fn_escapes_are_capped_at_max_escape_depth`,
      `deeply_nested_count_big_is_capped_at_max_escape_depth` (the current
      recursion overflows the stack at ~3,000 levels);
      `unterminated_fn_escape_is_linear_and_unchanged`,
      `unterminated_count_big_is_linear_and_unchanged` (the current rescans
      are quadratic); `strict_decode_rejects_invalid_cp_acp`,
      `ansi_normalizer_returns_decoded_string` (the current ANSI path is lossy
      and returns bytes); `top_rewrite_disqualifies_offset_fetch_limit_and_second_top`;
      `bracket_identifier_context_boundaries` (the subscript half);
      `fuzz_target_sql_normalize`.
    - The invalid-`CP_ACP` harness tests
      (`exec_direct_rejects_invalid_cp_acp_with_22018`,
      `prepare_rejects_invalid_cp_acp_with_22018`,
      `native_sql_rejects_invalid_cp_acp_with_22018`) skip on CP1252 because
      every byte is defined; on a code page with an invalid byte they are red
      before implementation (the current decode is lossy and sends a request).
  - GREEN before implementation, regression pins:
    `top_offset_inside_string_literal_rewritten`,
    `bracket_identifier_context_boundaries` (the allowed-unit half),
    `native_sql_w_preserves_lone_surrogate`,
    `exec_direct_ansi_non_ascii_round_trips`, and the existing golden tests.
  - The fixture commit itself is red only on the new golden cases and the new
    harness tests; the existing golden tests stay green.

## Conflicts / pending

- No SQL Server capture applies: the behavior is host-local normalization and
  encoding, and no server response can express a subscript, a depth cap, or an
  invalid `CP_ACP` byte. The golden file and the mock-backed harness tests are
  the oracle.
- The reference is silent on invalid statement-text encoding; the `22018`
  choice is a host decision (see "Reference silence on statement-text
  encoding" and "Host decisions").
- The `.claude/rules/wire-protocol.md` edit is operator-owned; the lane cannot
  write `.claude/`. The required edits are recorded in `docs/archive/deferred.md`
  (2026-12-18).
- ADR 0017 §2/§3 and `docs/developer/sidecar-guide.md` §5b are amended in this fixture
  commit to match the rules above.
