# SQLExecDirectW (Phase 5)

## Reference

- [SQLExecDirect function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
- [Unicode](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode?view=sql-server-ver17)
- Windows SDK `um/sql.h` (10.0.26100.0) for `SQLWCHAR`, `SQL_NTS`, and `SQLINTEGER`.

This is a **reference-derived spec**. There is no SQL Server capture for the wide
entrypoint and CI has no SQL Server, so no `ScenarioDefinition` is added and
`test-data/expected/function-baselines.json` is unchanged. The precedent is
`docs/test-specs/phase-5/sql-driver-connect-w.md` and
`docs/test-specs/phase-5/sql-connect-w.md`. The test of record is the direct-FFI
ABI test; the capture-based replay set is unchanged.

The target is `SQLExecDirectW` only. The ANSI `SQLExecDirect` is already landed
(`sdk/src/odbc/ffi/statement.rs`) and is the behavioral template. The wide form
changes only the boundary: `StatementText` is UTF-16LE and `TextLength` is a
`SQLWCHAR` (16-bit unit) count. The decoded Rust `String` goes through the
existing shared prepare+execute path, so this slice adds no protocol frame and
no sidecar-visible width. Statement text is read by the statement-text reader
in `sdk/src/odbc/ffi/strings.rs`; its `MAX_STATEMENT_BYTES` /
`MAX_STATEMENT_UNITS` caps are defined in `sdk/src/odbc/statement_text.rs` and
derived from the 64 MiB gRPC message bound (see
step 6); other input strings keep `MAX_STRING_BYTES` / `MAX_STRING_UNITS`.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Syntax

```cpp
  
SQLRETURN SQLExecDirect(  
     SQLHSTMT     StatementHandle,  
     SQLCHAR *    StatementText,  
     SQLINTEGER   TextLength);  
```

The wide form `SQLExecDirectW` substitutes `SQLWCHAR *` for `StatementText`;
`TextLength` stays `SQLINTEGER`.

### Arguments

*StatementHandle* [Input] Statement handle.

*StatementText* [Input] SQL statement to be executed.

*TextLength* [Input] Length of \**StatementText* in characters.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NEED\_DATA, SQL\_STILL\_EXECUTING, SQL\_ERROR, SQL\_NO\_DATA, SQL\_INVALID\_HANDLE, or SQL\_PARAM\_DATA\_AVAILABLE.

### SQLSTATE

The function page's table, verbatim. The notation "(DM)" precedes the
descriptions of SQLSTATEs returned by the Driver Manager; the return code
associated with each SQLSTATE value is SQL\_ERROR unless noted otherwise.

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
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the \*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | (DM) \**StatementText* was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLExecDirect** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The argument *TextLength* was less than or equal to 0 but not equal to SQL\_NTS. A parameter value, set with **SQLBindParameter**, was a null pointer, and the parameter length value was not 0, SQL\_NULL\_DATA, SQL\_DATA\_AT\_EXEC, SQL\_DEFAULT\_PARAM, or less than or equal to SQL\_LEN\_DATA\_AT\_EXEC\_OFFSET. A parameter value, set with **SQLBindParameter**, was not a null pointer; the C data type was SQL\_C\_BINARY or SQL\_C\_CHAR; and the parameter length value was less than 0 but was not SQL\_NTS, SQL\_NULL\_DATA, SQL\_DATA\_AT\_EXEC, SQL\_DEFAULT\_PARAM, or less than or equal to SQL\_LEN\_DATA\_AT\_EXEC\_OFFSET. A parameter length value bound by **SQLBindParameter** was set to SQL\_DATA\_AT\_EXEC; the SQL type was either SQL\_LONGVARCHAR, SQL\_LONGVARBINARY, or a long data source-specific data type; and the SQL\_NEED\_LONG\_DATA\_LEN information type in **SQLGetInfo** was "Y". |
| HY105 | Invalid parameter type | The value specified for the argument *InputOutputType* in **SQLBindParameter** was SQL\_PARAM\_OUTPUT, and the parameter was an input parameter. |
| HY109 | Invalid cursor position | \**StatementText* contained a positioned update or delete statement, and the cursor was positioned (by **SQLSetPos** or **SQLFetchScroll**) on a row that had been deleted or could not be fetched. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The combination of the current settings of the SQL\_ATTR\_CONCURRENCY and SQL\_ATTR\_CURSOR\_TYPE statement attributes was not supported by the driver or data source. The SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_VARIABLE, and the SQL\_ATTR\_CURSOR\_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

SQLSTATEs this slice can produce: `HY009`, `HY090`, `HY000`, `08S01`, any
sidecar-supplied operation state passed through `handle_operation` (the mock's
`42S02` is used below), and `SQL_INVALID_HANDLE` (a return code, not an
SQLSTATE). The host sets `HY009` for a null text pointer, `HY090` for a zero or
negative length other than `SQL_NTS`, and `HY000` for statement text above
`MAX_STATEMENT_UNITS`. The landed ANSI implementation's parameter-snapshot states
(`07002` sidecar, `07006`, `07S01`, `22001`, `22003`, `22018`, `HYC00`, the
`HY090` parameter clauses, and bind-time `HY105`) are inherited unchanged; with
no bound parameters this slice produces none of them.

**States with no applicable row for this slice.** Do not assign them:

- `SQL_NO_DATA` (Returns, Comments: a searched UPDATE/INSERT/DELETE affecting
  no rows). The `OperationResponse` carries no affected-row status, so the
  direct path cannot report it; it returns `SQL_SUCCESS`. Deferred.
- `SQL_NEED_DATA` and `SQL_PARAM_DATA_AVAILABLE` (data-at-execution), and
  `SQL_STILL_EXECUTING`/`HY008` (async) are unreachable; data-at-execution
  kinds are rejected at bind time with `HYC00`, and async is out of scope.
- `HY010` has rows only for async and streamed/data-at-execution state, neither
  of which exists here. It is not produced.
- `24000` has rows only for positioned update/delete and cursor state. The
  landed `SQLExecDirect` does not reject an open cursor; a new execute replaces
  the result and cursor (contrast `SQLPrepare` and `SQLExecute`, which do
  reject `24000`).
- `HY001`/`HY013` are allocation paths with no injection in this tier.
- `08001` has **no row on this table**. The shared ANSI path sets it for a
  missing environment and for an unexpected reply; that is inherited host
  behavior and is not changed or newly exercised here (see Resolved decisions).

`HY009` and the `TextLength` clause of `HY090` are marked "(DM)" on the table,
but the landed ANSI host enforces both and the ABI tests bypass the Driver
Manager, so the wide form must match.

### Argument rules

Applicable rules from the function page, verbatim:

- *StatementText* [Input] SQL statement to be executed.
- *TextLength* [Input] Length of \**StatementText* in characters.

The function page contains no separate "Unicode" heading and no prose about
`SQL_NTS`; do not attribute either to it. `SQL_NTS` is `-3` in `um/sql.h`, and
the `HY090` row above accepts it by excluding it from the invalid-length rule.
The unit definition is on the Unicode Function Arguments page.

### Unicode argument units

Verbatim from [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17):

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

The same page's list of functions that support both Unicode (W) and ANSI (A)
versions includes **SQLExecDirect**. From [Unicode](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode?view=sql-server-ver17):

> Currently, the only Unicode encoding that ODBC supports is UCS-2, which uses a
> 16-bit integer (fixed length) to represent a character.

`SQLExecDirectW`'s `TextLength` is therefore count-of-characters, i.e.
**`SQLWCHAR` (16-bit word) counts**, confirmed by the page's explicit
`SQLExecDirectW` example. A non-BMP character encoded as a surrogate pair is two
`SQLWCHAR`s and counts as two. This is the entrypoint convention; it is distinct
from `SQL_C_WCHAR` **target buffers** (`SQLGetData`/`SQLBindCol`), whose
`BufferLength` and indicator stay byte-counted per the earlier architect
decision in `docs/archive/deferred.md`.

## Host behavior contract

The wide entrypoint mirrors `SQLExecDirect` exactly, with UTF-16LE `StatementText`
at the boundary. It decodes to a Rust `String` with the statement-text reader
in `strings.rs` (its `MAX_STATEMENT_BYTES`/`MAX_STATEMENT_UNITS` caps are
defined in `sdk/src/odbc/statement_text.rs`; see
step 6) and reuses the landed shared path: resolve the environment, snapshot
the APD, reset execution state, send
`ExecDirectRequest { connection_id, statement_id, query, max_rows: PAGE_SIZE,
parameters }`, and install the reply. The sidecar is not aware of the width and
no protocol field changes. There are no output arguments.

Validation and call order, checked in this order:

1. **Handle.** `guard_with_handle(SQL_HANDLE_STMT, ...)`; a wrong handle type, a
   null handle, a bogus token, or a stale/freed token is `SQL_INVALID_HANDLE`
   with no diagnostic.
2. **Connection state.** Resolve the statement's DBC; a disconnected
   connection is `SQL_INVALID_HANDLE` (the same condition `SQLDisconnect`
   leaves behind after invalidating the live statement, D1). Not `08003`, not
   `HY010`.
3. **Clear diagnostics** on the statement.
4. **Null text.** A null `StatementText` is `SQL_ERROR`/`HY009`. The null check
   precedes the length check, so a null pointer with `TextLength` 0 or `-5` is
   `HY009`, **not** `HY090` and **not** an empty string. (This entrypoint-level
   check comes before the statement-text reader; it overrides that reader's
   null-is-empty rule.)
5. **Length.** `TextLength <= 0 && TextLength != SQL_NTS` is
   `SQL_ERROR`/`HY090`. A non-null empty string must therefore be passed with
   `SQL_NTS` to be valid; explicit length 0 is `HY090`.
6. **Read the text** with the statement-text reader in `strings.rs`
   (`SQLINTEGER` is `i32` on 64-bit Windows; no narrowing, unlike `SQLConnectW`).
   Statement text has its own caps defined in `sdk/src/odbc/statement_text.rs`,
   derived from the 64 MiB gRPC message bound
   (`MAX_MESSAGE_SIZE`) minus envelope headroom: `STATEMENT_HEADROOM` = 64 KiB
   (65,536 bytes) for the envelope, request fields, and query field tag/length
   varint; `MAX_STATEMENT_BYTES` = `MAX_MESSAGE_SIZE - STATEMENT_HEADROOM` =
   67,043,328 bytes; and `MAX_STATEMENT_UNITS` = `MAX_STATEMENT_BYTES / 2` =
   33,521,664 `SQLWCHAR` units. Other input strings keep `MAX_STRING_BYTES`
   (1 MiB) / `MAX_STRING_UNITS` (524,288 units) and `HY090`.
   - `SQL_NTS` (`-3`) scans to the first NUL `SQLWCHAR`, bounded by
     `MAX_STATEMENT_UNITS` (33,521,664 units, a host limit). Reaching the bound
     without a NUL is `StringTooLong` -> `SQL_ERROR`/`HY000` (GeneralError).
   - Any other negative length was already rejected in step 5 (`HY090`).
   - A non-negative length reads exactly that many `SQLWCHAR`s (it does not scan
     for a NUL). `TextLength` is `SQLINTEGER`, so lengths above `i16::MAX` are
     valid; a length above `MAX_STATEMENT_UNITS` is `StringTooLong` ->
     `SQL_ERROR`/`HY000` and the buffer is **not** read. The bound is a host
     limit, not an ODBC rule.
   - Decode as UTF-16LE with the host's existing lossy convention
     (`String::from_utf16_lossy`); lone surrogates are not specified by the
     reference and are not tested.
   - **Empty decoded text is not a host error.** With `SQL_NTS` and an empty
     string the call forwards an empty query; the outcome is the sidecar's.
     The ANSI capture `exec_direct_empty_string` records `SQL_SUCCESS`.
7. **Missing environment** -> `SQL_ERROR`/`08001` (inherited ANSI host check;
   `get_env` runs before the APD snapshot).
8. **Snapshot the APD** through `parameter::parameter_values`; a conversion
   failure is `SQL_ERROR` with that error's SQLSTATE and leaves the statement
   unchanged. With no bindings the parameter list is empty. This path is shared
   with ANSI and unchanged.
9. **Reset and send.** `reset_execution()`, `clear_prepared()`, clear the
   buffered result and IRD, then send `exec_direct`.
10. **Reply.**
    - `OperationResponse.success == true`: install `result`/`page` with the
      execute row-count rule (empty initial page -> 0; otherwise `-1`),
      materialize the IRD from the result columns, mark the statement executed,
      `SQL_SUCCESS`.
    - `success == false`: mapped through `handle_operation` (its SQLSTATE,
      `HY000` when blank).
    - An unexpected response body -> `SQL_ERROR`/`08001` (inherited ANSI).
    - A transport failure -> `SQL_ERROR`/`08S01` and `env.shutdown()`.
11. **Return.** `SQL_SUCCESS`, `SQL_ERROR`, or `SQL_INVALID_HANDLE` only. The
    reference's `SQL_SUCCESS_WITH_INFO`, `SQL_NO_DATA`, `SQL_NEED_DATA`,
    `SQL_PARAM_DATA_AVAILABLE`, and `SQL_STILL_EXECUTING` are unreachable in
    this slice (no output buffer, no affected-row status, no data-at-execution,
    no async).

An open cursor does not block: the landed ANSI `SQLExecDirect` replaces the
previous result and prepared state, so a directly executed statement is
re-executable and no `24000` is produced. This is the opposite of `SQLPrepare`
and `SQLExecute`; parity requires the wide form to behave the same.

Out of scope: data-at-execution and output parameters, async/cancel, query
timeouts, client-side statement rewriting/escape-sequence translation,
`SQLMoreResults`, positioned update/delete, and server-side syntax validation
(the sidecar owns it; the mock defers unknown SQL).

## Scenarios

No `ScenarioDefinition` is added: the behavior is host-local at the entrypoint,
the sidecar sees the same `exec_direct` frame, and no SQL Server capture is
available. Each row below is a host test scenario, classified for replay.

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `exec_direct_w_utf16_select_rows` | A UTF-16 modeled query with `SQL_NTS` executes and the mock's rows/metadata come back; one `request exec_direct` frame. | none / portable (driver-owned; no capture exists) | ABI 1 |
| `exec_direct_w_explicit_prefix_selects_text` | `TextLength` counts `SQLWCHAR`s: an explicit length selects the prefix and excludes trailing text that would change the result. | none / portable | ABI 2 |
| `exec_direct_w_nts_stops_at_nul` | `SQL_NTS` stops at the first NUL unit; trailing units after it do not reach the sidecar. | none / portable | ABI 3 |
| `exec_direct_w_non_ascii_text` | A non-ASCII portion decodes without corrupting the query; exact code points are covered by the reader unit test. | none / portable | ABI 4 |
| `exec_direct_w_empty_text` | An empty string with `SQL_NTS` is forwarded, not rejected, and succeeds (ANSI capture parity). | none / portable | ABI 5 |
| `exec_direct_w_null_text` | A null pointer is `HY009`; the null check precedes the length check (a null with `-5` is still `HY009`). | none / dm (reference-only; the DM gates it before the driver) | ABI 6 |
| `exec_direct_w_zero_length` | A non-null text with `TextLength` 0 is `HY090`; no frame is sent. | none / portable | ABI 7 |
| `exec_direct_w_negative_length` | A negative `TextLength` other than `SQL_NTS` is `HY090`; no frame is sent. | none / portable | ABI 8 |
| `exec_direct_w_length_above_host_bound` | An explicit length above `MAX_STATEMENT_UNITS` is `HY000` without reading the buffer; a length above the old 524,288-unit cap but at or below `MAX_STATEMENT_UNITS` succeeds. | none / portable | ABI 9 |
| `exec_direct_w_reuses_statement` | A second execute on the same statement replaces the open cursor (no `24000`); a non-query then reports 0 columns. | none / portable | ABI 10 |
| `exec_direct_w_sidecar_rejection` | A text containing `FAIL` reaches the sidecar and its `42S02` maps through `handle_operation`. | none / portable | ABI 11 |
| `exec_direct_w_invalid_handle` | A null STMT, a freed STMT, and a statement after `SQLDisconnect` are `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates it before the driver) | ABI 12 |
| `exec_direct_w_transport_failure` | A transport failure is `08S01` and shuts the sidecar down. | none / portable | inherited (`statement_exec_direct`; ANSI) |
| `exec_direct_w_parameter_snapshot` | Bound-parameter conversion states precede the round trip and leave the statement unchanged. | none / portable | inherited (`statement_exec_direct`; ANSI) |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change.

## Expected outcomes

| Call | Condition | Return | SQLSTATE | Observable |
|---|---|---|---|---|
| `SQLExecDirectW` | modeled SELECT, `SQL_NTS` | `SQL_SUCCESS` | — | one `request exec_direct`; 1 column `name`; `SQLFetch` -> `Alice`; 5 more rows then `SQL_NO_DATA` |
| `SQLExecDirectW` | explicit `TextLength` = prefix units, buffer continues ` where 1 = 0` | `SQL_SUCCESS` | — | rows are returned (whole-buffer execution would return 0 rows) |
| `SQLExecDirectW` | `SQL_NTS`, `\0` then ` where 1 = 0` | `SQL_SUCCESS` | — | rows are returned (no trailing units sent) |
| `SQLExecDirectW` | trailing non-ASCII comment | `SQL_SUCCESS` | — | rows are returned; exact units via `strings.rs::wide_non_ascii_round_trips` |
| `SQLExecDirectW` | empty string, `SQL_NTS` | `SQL_SUCCESS` | — | one frame; mock success (ANSI `exec_direct_empty_string` parity) |
| `SQLExecDirectW` | null pointer, `TextLength` -5 | `SQL_ERROR` | `HY009` | no new frame; no length error |
| `SQLExecDirectW` | non-null text, `TextLength` 0 | `SQL_ERROR` | `HY090` | no new frame |
| `SQLExecDirectW` | non-null text, `TextLength` -5 | `SQL_ERROR` | `HY090` | no new frame |
| `SQLExecDirectW` | non-null buffer, `TextLength` 600,000 (above the old 524,288-unit cap, at or below `MAX_STATEMENT_UNITS`) | `SQL_SUCCESS` | — | one new frame; the text is read and sent |
| `SQLExecDirectW` | non-null small buffer, `TextLength` 33,521,665 (above `MAX_STATEMENT_UNITS`) | `SQL_ERROR` | `HY000` | no new frame; buffer never read |
| `SQLExecDirectW` | execute SELECT, fetch, execute it again | `SQL_SUCCESS` | — | cursor reset; `SQLFetch` -> `Alice` again |
| `SQLExecDirectW` | re-execute `set nocount on` on the same statement | `SQL_SUCCESS` | — | `SQLNumResultCols` -> 0 |
| `SQLExecDirectW` | text containing `FAIL`, `MOCK_SIDECAR_SQLSTATE=42S02` | `SQL_ERROR` | `42S02` | mapped through `handle_operation` |
| `SQLExecDirectW` | null / freed STMT, or statement after disconnect | `SQL_INVALID_HANDLE` | — | no diagnostic |
| `SQLExecDirectW` | transport failure | `SQL_ERROR` | `08S01` | sidecar shut down |
| `SQLExecDirectW` | sidecar operation failure with a blank state | `SQL_ERROR` | `HY000` | inherited `handle_operation` |

The statement-text reader is covered by the new `strings.rs` unit tests (see
Unit tests); the existing `wide_*` tests remain for the other input strings.

## Test plan

### `sdk/abi-tests/tests/statement_execution.rs::exec_direct_w_through_the_dll`

Mirror `driver_connect_w_through_the_dll` (same `CONFIG_ENV_LOCK`, temporary
`driver.properties`, mock sidecar, env/attr/DBC/STMT allocation and cleanup).
Add:

- `type ExecDirectWFn = unsafe extern "system" fn(SqlHandle, *mut u16, i32) -> SqlReturn;`
- reuse `wide(text)` (`common/mod.rs::wide`) and `diagnostic_state`
  (`common/mod.rs::diagnostic_state`); load `SQLNumResultCols`, `SQLDescribeCol`, `SQLFetch`,
  and `SQLGetData` with their existing aliases.

Before allocating the environment, set `MOCK_SIDECAR_REPORT` to a temp file and
set `MOCK_SIDECAR_SQLSTATE=42S02`; the mock inherits both at spawn. Remove both
variables after freeing the handles, under `CONFIG_ENV_LOCK`. Add a helper that
counts lines equal to `request exec_direct` in the report file so each call can
assert whether a frame was sent.

The mock **does not report the `exec_direct` SQL text**. Its report channel logs
only the generic `request exec_direct` line (`request_name`); it logs the query
text only for `prepare`. The assertion is therefore behavioral: the modeled
query yields the mock's rows and metadata (which proves the decoded text reached
the sidecar and matched), the frame counter proves the round trip, and
`strings.rs::wide_*` remains the code-point-level oracle. A mock report
extension for `exec_direct` text would be a separate fixture change and is not
part of this slice.

Assertions, in this order (one connected DBC; allocate one STMT and reuse it
where the scenario allows):

1. `wide("select name from customers order by customer_id")`, `SQL_NTS` ->
   `SQL_SUCCESS`; exactly one new `request exec_direct`; `SQLNumResultCols` 1;
   `SQLDescribeCol` name `name` (length 4); `SQLFetch` `SQL_SUCCESS`;
   `SQLGetData(SQL_C_CHAR)` `Alice\0`; five more `SQLFetch` `SQL_SUCCESS`, then
   `SQL_NTS`-style end (`SQL_NO_DATA`) twice.
2. Buffer `wide("select name from customers order by customer_id where 1 = 0")`
   with `TextLength` = unit count of the prefix (`"...customer_id"`, no trailing
   space) -> `SQL_SUCCESS`; `SQLNumResultCols` 1 and `SQLFetch` `SQL_SUCCESS`
   with `Alice` (a whole-buffer send hits the mock's `where 1 = 0` branch and
   returns 0 rows).
3. Buffer units for `"select name from customers order by customer_id\0 where 1 = 0"`
   (a NUL after the query, trailing units after it), `SQL_NTS` -> `SQL_SUCCESS`;
   rows as in (1).
4. A buffer whose query is the modeled SELECT plus a trailing
   ` -- café` comment, `SQL_NTS` -> `SQL_SUCCESS`; rows as in (1). This proves
   the non-ASCII units did not shift or break the ASCII prefix; exact code
   points are the reader unit test's job.
5. Empty UTF-16 buffer (just the NUL) with `SQL_NTS` -> `SQL_SUCCESS`; one new
   `request exec_direct`. Do not fetch: the capture asserts the return only.
6. Null `StatementText` with `TextLength` `-5` -> `SQL_ERROR`,
   `diagnostic_state` `HY009`; the frame count does not change (the null check
   precedes both the length check and the round trip).
7. Non-null `wide("select 1")`, `TextLength` 0 -> `SQL_ERROR`, `HY090`; frame
   count unchanged.
8. Non-null `wide("select 1")`, `TextLength` `-5` -> `SQL_ERROR`, `HY090`;
   frame count unchanged.
9. Above-old-cap success: a buffer of 600,000 `SQLWCHAR` units (above the old
   524,288-unit `MAX_STRING_UNITS` cap, at or below `MAX_STATEMENT_UNITS`) with
   `TextLength` 600,000 -> `SQL_SUCCESS`; one new `request exec_direct` frame.
   Above-new-cap rejection: a non-null small buffer with `TextLength`
   `33_521_665` (above `MAX_STATEMENT_UNITS`) -> `SQL_ERROR`, `HY000`; frame
   count unchanged; the buffer is not read.
10. Execute the modeled SELECT, `SQLFetch` once, then execute it again ->
    `SQL_SUCCESS` and `SQLFetch` yields `Alice` again (cursor reset, no
    `24000`); then execute `wide("set nocount on")` -> `SQL_SUCCESS` and
    `SQLNumResultCols` 0.
11. `wide("select 1 FAIL")`, `SQL_NTS` -> `SQL_ERROR`, `diagnostic_state`
    `42S02` (from `MOCK_SIDECAR_SQLSTATE`); one new `request exec_direct`.
12. Null STMT -> `SQL_INVALID_HANDLE`; a freshly allocated then freed STMT ->
    `SQL_INVALID_HANDLE`; a STMT allocated while connected, then
    `SQLDisconnect`, then `SQLExecDirectW` -> `SQL_INVALID_HANDLE` (no
    diagnostic for any).

Cleanup frees the STMT (if still valid), DBC, and ENV. Transport failure
(`08S01`) and the parameter-snapshot states stay in the ANSI SDK tier
(`test-harness/tests/statement_exec_direct.rs`); do not add a mock mode or a
new helper for them. The ANSI above-old-cap/above-new-cap cases are in
`test-harness/tests/statement_exec_direct.rs` (see "ANSI tests this spec
mirrors").

### Unit tests

`sdk/src/odbc/ffi/strings.rs` gains statement-text reader unit tests; the
constants live in `sdk/src/odbc/statement_text.rs`. The
reader is cap-parameterized (e.g., private `read_bytes_with_cap` /
`read_wide_units_with_cap` helpers) so the `SQL_NTS` scan bound is tested
without a 67 MB buffer. Cover, for both ANSI and wide forms:

- the constants: `STATEMENT_HEADROOM` = 65,536, `MAX_STATEMENT_BYTES` =
  67,043,328, `MAX_STATEMENT_UNITS` = 33,521,664, and `MAX_STATEMENT_BYTES ==
  MAX_MESSAGE_SIZE - STATEMENT_HEADROOM`;
- an explicit length above the cap -> `StringTooLong` without reading the
  buffer (a small cap and a tiny buffer suffice);
- a `SQL_NTS` scan that reaches the cap without a NUL -> `StringTooLong`;
- a `SQL_NTS` scan that finds a NUL before the cap -> success;
- an explicit length at the cap -> success;
- a negative length other than `SQL_NTS` -> `InvalidLength`;
- a null pointer -> empty.

The existing `wide_*` tests remain for the other input strings, which keep
`MAX_STRING_BYTES` / `MAX_STRING_UNITS` and `HY090`.

### ANSI tests this spec mirrors

- `test-harness/tests/statement_exec_direct.rs::statement_exec_direct`
  (lines 37-97): `select 1` with `SQL_NTS`; null text -> `HY009`; length 0 and
  `-5` -> `HY090`; explicit length 8 sends only the prefix (the `FAIL` beyond
  it is not seen); `SQL_NTS` sees `FAIL` -> `HY000`; a 40,000 length is
  accepted; null/bogus/disconnected handles -> `SQL_INVALID_HANDLE`. Add the
  ANSI cap cases: a 1,048,577-byte statement (one above the old
  `MAX_STRING_BYTES` cap, at or below `MAX_STATEMENT_BYTES`) -> `SQL_SUCCESS`;
  a small buffer with `TextLength` above `MAX_STATEMENT_BYTES` (e.g.,
  `67_043_329`) -> `SQL_ERROR`/`HY000`, no new frame (report line count
  unchanged), buffer unread.
- `sdk/abi-tests/tests/connect.rs::allocates_sets_env_attr_and_frees_through_the_dll`
  (lines 450-488): `SQLExecDirect` `SQL_NTS` -> `SQL_SUCCESS`, six rows,
  `SQLGetData` `1\0`, then `SQL_NO_DATA`; a null handle is
  `SQL_INVALID_HANDLE`.
- Captured replay scenarios (unchanged): `exec_direct_valid_select`,
  `exec_direct_invalid_sql`, `exec_direct_before_connect`,
  `exec_direct_empty_string` (`SQL_SUCCESS`), `exec_direct_null_sql`
  (`HY009`, `dm`), `exec_direct_explicit_length`, `exec_direct_after_prepare`,
  and `execute_after_exec_direct`.

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, and `KNOWN_CALLS`
  are unchanged; the replay runner keeps driving ANSI `SQLExecDirect` only.
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). Every
  `exec_direct_*` scenario keeps its current outcome: the flex/portable ones
  replay green and `exec_direct_null_sql` stays `dm`/never replayed.
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `set_env_attr_invalid_attribute`, `connect_empty_connection_string`, and
  `diag_rec_iteration` are unchanged; `SQLExecDirectW` does not touch their
  capture or host result.
- Assertions: direct `assert_eq!` for the return code, `diagnostic_state` for
  the SQLSTATE, the report-file `request exec_direct` line count, and
  `SQLNumResultCols`/`SQLDescribeCol`/`SQLFetch`/`SQLGetData` for the executed
  text's observable effect. No `step_matches` changes.

## Shared-file updates (coder)

- `sdk/abi-tests/exported-symbols.txt`: add `SQLExecDirectW` beside
  `SQLExecDirect`. `sdk/abi-tests/tests/export_table.rs` compares the actual
  DLL export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` then covers the
  symbol. Add `ExecDirectWFn` and `exec_direct_w_through_the_dll`.
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/developer/conformance-matrix.md`: title "the 38 exports" -> "the 39 exports"; add
  a `SQLExecDirectW` row (reference-derived; UTF-16LE `StatementText`,
  `SQLWCHAR`-counted `TextLength`, null text `HY009`, bad length `HY090`, shared
  sidecar mapping/`08S01`, open cursor replaced rather than `24000`, no output
  arguments; ABI `exec_direct_w_through_the_dll`; no capture exists) and extend
  the no-capture note to name all three wide entrypoints.
- `docs/handoff.md`: "Implemented surface: 38 exports" -> 39 with
  `SQLExecDirectW`; "two Phase 5 wide entrypoints (`SQLDriverConnectW` and
  `SQLConnectW`)" -> three, adding `SQLExecDirectW`; keep "the remaining wide
  entrypoints remain".
- `DEVELOPMENT.md`: "the 38 exports" -> 39 (line 175); the ABI row's test count
  `21` -> `22` (line 144). Unit-test counts do not change (no new unit tests).
- `docs/archive/roadmap.md`: the Phase 5 ledger line (line 713) gains the wide
  `SQLExecDirectW` beside `SQLDriverConnectW` and `SQLConnectW`.
- `sdk/src/odbc/ffi/mod.rs`: add `SQLExecDirectW` to the `statement` re-export
  list (line 33-36).
- `sdk/src/odbc/functions.rs`: **no change.** `SQL_API_SQLEXECDIRECT` (id 11)
  is already `supported = true` and covers both the ANSI and wide symbols; the W
  export is a new symbol, not a new id. Verified: id 11 exists at
  `functions.rs:89`.
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 38)` (line 146); update the comment to "39 exported
  symbols over 36 supported ids (the three W symbols share ids 7, 11, and 41)".
- No baseline, generated CSV, proto, sample, or replay-runner changes. No
  `sdk/` behavior change beyond the new `SQLExecDirectW` export in
  `sdk/src/odbc/ffi/statement.rs`.

## Resolved decisions / deferred

1. **Units: WCHAR counts.** `TextLength` is a `SQLWCHAR` (16-bit word) count.
   The Unicode Function Arguments page names `SQLExecDirect` in the ANSI/Unicode
   list and gives `SQLExecDirectW` as the explicit count-of-characters example.
   This is not the `SQL_C_WCHAR` target-buffer byte convention in
   `docs/archive/deferred.md`.
2. **Null text: `HY009`, checked first.** A null `StatementText` is `HY009`
   regardless of `TextLength`; the entrypoint's null check precedes the length
   check and the shared reader. The reference marks `HY009` (DM), but the landed
   ANSI host enforces it and the capture `exec_direct_null_sql` records
   `HY009`; parity requires the same.
3. **Empty text: forwarded, not rejected.** A non-null empty string with
   `SQL_NTS` passes validation and is executed as an empty query; the sidecar
   owns the result. The ANSI capture `exec_direct_empty_string` is
   `SQL_SUCCESS`; the mock returns `SQL_SUCCESS` too. Explicit `TextLength` 0
   is `HY090` (decision 4).
4. **Bad length: `HY090`.** `TextLength <= 0` other than `SQL_NTS` is `HY090`,
   including explicit 0; a negative other than `SQL_NTS` is `HY090`. This is the
   reference's `HY090` clause (DM) enforced by the landed ANSI host; the ANSI
   SDK test asserts both.
5. **Open cursor is replaced, no `24000`.** The landed `SQLExecDirect` resets
   the execution state and installs a new result. Re-execution is allowed; the
   spec does not assign `24000` or `HY010` to this function.
6. **`SQL_NO_DATA`, `SQL_NEED_DATA`, `SQL_PARAM_DATA_AVAILABLE`,
   `SQL_STILL_EXECUTING`, `HY010`, `HY008` are unreachable.** The protocol has
   no affected-row status, data-at-execution kinds are rejected at bind time,
   and async is out of scope. No scenario asserts them.
7. **Inherited `08001`.** The shared ANSI path sets `08001` for a missing
   environment or an unexpected reply; the `SQLExecDirect` table has no `08001`
   row. This is pre-existing ANSI behavior, not introduced or changed by the
   wide form, and no scenario asserts it. Recorded here for the reviewer.
8. **Parameter states are inherited unchanged.** The APD snapshot and its
   conversion SQLSTATEs run before the round trip and are independent of the
   text width; the ANSI SDK tier covers them.
9. **Length above `MAX_STATEMENT_UNITS` maps to `HY000`.** Statement text has
   its own caps derived from the 64 MiB gRPC message bound minus 64 KiB
   envelope headroom (`MAX_STATEMENT_BYTES` = 67,043,328 bytes,
   `MAX_STATEMENT_UNITS` = 33,521,664 units). An explicit length above the cap
   or a `SQL_NTS` scan that reaches the cap without a NUL is `StringTooLong` ->
   `SQL_ERROR`/`HY000` (GeneralError), not `HY090`; the buffer is not read for
   an explicit over-cap length. A negative length other than `SQL_NTS` stays
   `HY090`, and a null pointer stays `HY009`. The final encoded-request check
   (`OversizeRequest`) remains authoritative and already maps to `HY000`.

## Open questions

1. The mock does **not** echo the `exec_direct` SQL text (only `request
   exec_direct`; `prepare` echoes its query). Exact decoded text, and therefore
   exact non-ASCII code points at this entrypoint, cannot be asserted
   end-to-end. This spec relies on the modeled-query row effect plus the
   `strings.rs::wide_*` unit tests. Confirm that is acceptable, or authorize a
   separate fixture change that extends the mock's report channel.
2. **Resolved (F4, 2026-12-05, PR #109):** an unexpected well-formed sidecar
   reply is `SQL_ERROR`/`HY000` on every entrypoint, per the wire rule's
   protocol-error state; `08001` remains only for a missing environment and
   establishing-connection failures, and `08S01` remains the transport state.
   See `docs/audits/architecture/agreed-findings.md` F4.
3. `SQL_NO_DATA` for searched DML needs an affected-row status on
   `OperationResponse`; confirm it remains deferred rather than approximated.

## Conflicts / pending

- None. No reference/capture conflict: there is no capture for this entrypoint.
