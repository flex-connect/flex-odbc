# SQLBindParameter, SQLNumParams, SQLDescribeParam (Phase 3)

## Reference

- SQLBindParameter:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17
- SQLNumParams:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnumparams-function?view=sql-server-ver17
- SQLDescribeParam:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribeparam-function?view=sql-server-ver17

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
| HY021 | Inconsistent descriptor information | The descriptor information checked during a consistency check was not consistent. ... |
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

## Scope of this slice

`SQLBindParameter` is host-local APD state and sends nothing to the sidecar at
bind time. `SQLExecDirect` and `SQLExecute` snapshot the bindings, convert each
C value to the bound SQL type, and send `repeated Parameter { number, sql_type,
value }` with the request (ADR 0004); the mock and the three CSV samples
substitute each `?` marker with the value's SQL literal. The conversion matrix
is a subset of the reference
(text-to-decimal, text-to-timestamp, date/time targets, and data-at-execution
are deferred; see "Conflicts / pending").
`SQLNumParams` is host-local and reports 0 as a placeholder: the real count is
the number of parameter markers in the prepared text, and the host does not
parse markers. `SQLDescribeParam` is sidecar-backed: the host forwards a
`describe_param` request and the sidecar parses the markers. The mock sidecar
implements that parsing so the SDK and ABI tiers exercise the channel, and the
three CSV samples parse markers the same way for the cross-implementation tier:
`?` counts only outside single-quoted text, so a quoted `?` is a literal. The
three samples also substitute the bound input values into the text, rendering
each as a SQL literal (ADR 0004).

## Scenarios

These are direct SDK conformance tests (`test-harness/tests/statement_bind_parameter.rs`),
not captured SQL Server scenarios. Each test's `SidecarConfig` runs the mock so a
stray frame would be observable.

| Scenario | Portability | What it proves |
|---|---|---|
| `bind_parameter_is_host_local_across_bind_rebind_and_null` | host-local | Bind and rebind succeed; a null `ParameterValuePtr` with `SQL_NULL_DATA` binds a NULL parameter (it does not unbind); no sidecar frame is sent. |
| `bind_parameter_argument_rules_match_the_reference` | host-local | `07009` (number < 1), `HY003`, `HY004`, `HY090`, `HY105`, `HY009` (null value with a null or ordinary indicator; null indicator with a value), `HY104`, `HYC00` for output/streamed parameters, and `SQL_SUCCESS` for a null value with a data-at-execution indicator. |
| `num_params_is_a_zero_placeholder_after_prepare` | mock sidecar | `HY010` before prepare; 0 after prepare; bindings and `SQL_RESET_PARAMS` do not change the reported count. |
| `describe_param_reports_the_sidecar_parameter_metadata` | mock sidecar | `HY010` before prepare; the mock's per-marker records (VARCHAR, ColumnSize `10 * n`, digits 0, `SQL_NULLABLE`) for parameters 1 and 2; `07009` for 0 and for a number past the markers; a binding does not change the answer; a statement with no markers reports no parameters. |
| `describe_param_ignores_markers_inside_string_literals` | mock sidecar | A quoted `?` is a literal, not a marker: `select '?' ... where id = ?` has one parameter, so parameter 2 is `07009`. |
| `describe_param_rejects_malformed_sidecar_metadata` | mock sidecar | A successful reply whose SQL type is not a valid ODBC type is `HY000`. |
| `describe_param_reports_a_transport_failure` | mock sidecar | A sidecar that exits after prepare makes `SQLDescribeParam` `08S01` and leaves the process exited. |

The execution half is in
`test-harness/tests/statement_parameter_execution.rs` against the mock's
`select name from customers where customer_id = ?` shape (the substituted
literal selects the row):

| Scenario | Portability | What it proves |
|---|---|---|
| `exec_direct_sends_a_text_binding_converted_to_the_sql_type` | mock sidecar | `SQL_C_CHAR` `"3"` bound as `SQL_INTEGER` is converted, sent, and substituted; the row is `Carol`. |
| `execute_sends_the_current_apd_snapshot_each_time` | mock sidecar | A prepared statement executes with `1` (`Alice`), then a rebind to `2` is sent by the next `SQLExecute` (`Bob`). |
| `a_null_parameter_is_sent_as_a_null_cell` | mock sidecar | A NULL binding arrives as a NULL cell; the substituted `= NULL` matches no row (empty page, row count 0). |
| `execute_rejects_deferred_and_unconvertible_parameter_values` | mock sidecar / host-local | Data-at-execution is `HYC00` with no frame sent; `SQL_C_DOUBLE` to `SQL_INTEGER` is `07006`; non-numeric text is `22018`; out-of-range text is `22003`; `SQL_C_WCHAR` converts like `SQL_C_CHAR`. |
| `the_mock_rejects_a_marker_count_mismatch` | mock sidecar | One binding for two markers, and no bindings after `SQL_RESET_PARAMS`, are the mock's `07001`. |

## Expected outcomes

| Call | Return | SQLSTATE | State |
|---|---|---|---|
| `SQLBindParameter(stmt, 0, ...)` | `SQL_ERROR` | `07009` | any (checked before prepare) |
| `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT, 9999, ...)` | `SQL_ERROR` | `HY003` | any |
| `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT, SQL_C_CHAR, 9999, ...)` | `SQL_ERROR` | `HY004` | any |
| `SQLBindParameter(stmt, 1, ..., BufferLength = -1)` | `SQL_ERROR` | `HY090` | any |
| `SQLBindParameter(stmt, 1, 99, ...)` | `SQL_ERROR` | `HY105` | any |
| `SQLBindParameter(stmt, 1, SQL_PARAM_OUTPUT` / `INPUT_OUTPUT` / streamed, ...)` | `SQL_ERROR` | `HYC00` | any |
| `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT, ..., StrLen_or_IndPtr = null)` | `SQL_ERROR` | `HY009` | any |
| `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT, ..., ParameterValuePtr = null, *StrLen_or_IndPtr = SQL_NULL_DATA)` | `SQL_SUCCESS` | — | a NULL parameter is bound |
| `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT, ..., ParameterValuePtr = null, *StrLen_or_IndPtr = 9)` | `SQL_ERROR` | `HY009` | any |
| `SQLBindParameter(stmt, 1, ..., DecimalDigits = -1)` | `SQL_ERROR` | `HY104` | any |
| `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT, ..., ParameterValuePtr = null, *StrLen_or_IndPtr = SQL_DATA_AT_EXEC)` | `SQL_SUCCESS` | — | a data-at-execution parameter is bound |
| `SQLExecute` / `SQLExecDirect` with a data-at-execution binding | `SQL_ERROR` | `HYC00` | bound; no request is sent |
| `SQLExecute` / `SQLExecDirect` with `SQL_C_DOUBLE` bound to `SQL_INTEGER` | `SQL_ERROR` | `07006` | bound; no request is sent |
| `SQLExecute` / `SQLExecDirect` with non-numeric text bound to a numeric type | `SQL_ERROR` | `22018` | bound; no request is sent |
| `SQLExecute` / `SQLExecDirect` with out-of-range numeric text | `SQL_ERROR` | `22003` | bound; no request is sent |
| `SQLExecDirect` with fewer bindings than markers | `SQL_ERROR` | `07001` | mock reply |
| `SQLNumParams(stmt)` | `SQL_ERROR` | `HY010` | before a successful prepare |
| `SQLNumParams(stmt)` | `SQL_SUCCESS`, count = 0 | — | prepared (placeholder) |
| `SQLDescribeParam(stmt, 1)` | `SQL_ERROR` | `HY010` | before a successful prepare |
| `SQLDescribeParam(stmt, 0)` | `SQL_ERROR` | `07009` | prepared |
| `SQLDescribeParam(stmt, n)` past the markers | `SQL_ERROR` | `07009` | prepared (sidecar reply) |
| `SQLDescribeParam(stmt, 1)` on `select ... where name = ? and id = ?` | `SQL_SUCCESS`, VARCHAR/10/0/`SQL_NULLABLE` | — | prepared (mock record) |
| `SQLDescribeParam(stmt, 1)` with malformed metadata | `SQL_ERROR` | `HY000` | prepared (mock reply) |
| `SQLDescribeParam(stmt, 1)` after the sidecar exits | `SQL_ERROR` | `08S01` | prepared |

## Replay plan

- No `function-baselines.json` scenarios are added: there is no SQL Server capture
  for these functions (see below), so the golden replay set and `PENDING_REPLAY`
  are unchanged.
- `DriverApi` surface: the harness gains free functions `bind_parameter`,
  `num_params`, and `describe_param`; the ABI tier resolves the three exports by
  name in `bind_parameter_through_the_dll`.
- Assertions: direct return codes and `SQLSTATE`s; the host-local no-frame check
  compares the mock report file before and after the binds; the describe tests
  read the mock's deterministic per-parameter records.

## Conflicts / pending

- **No SQL Server capture for the Phase 3 functions.** `tools/sqlserver-baseline`
  has no `SQLBindParameter`/`SQLNumParams`/`SQLDescribeParam` P/Invoke wrappers,
  and the SQL Server container credentials are not available to the agent in this
  session. The expectations above are reference-derived and mock-verified, not
  SQL-Server-captured. Recorded in `docs/deferred.md`.
- **`SQLNumParams` reports 0 as a placeholder.**
  The reference defines the answer as the IPD `SQL_DESC_COUNT`, i.e. the number of
  parameter markers the statement contains. The real count requires sidecar-side
  marker parsing; until the wire answers it, the host reports 0 regardless of
  bindings. Deferred; the execution wire (ADR 0004) and `describe_param` prove
  the sidecar can parse markers, so the count can ride on that parsing.
- **`SQLNumParams` requires `SQLPrepare`.** The reference's argument rules say
  it can be called only after `SQLPrepare`; its `HY010` row also names
  `SQLExecDirect`. The host follows the argument rule, so a directly executed
  statement is `HY010` (and the count is the 0 placeholder either way).
- **`SQLDescribeParam` needs a sidecar that parses markers.**
  The reference reads `SQL_DESC_CONCISE_TYPE`/`SQL_DESC_NULLABLE` from the IPD,
  which the driver normally populates from the data source. The host forwards
  `describe_param` and reports the sidecar's record. The mock parses markers; the
  three CSV samples answer `HYC00` for `SQLDescribeParam` (sample marker parsing
  is a follow-up), but they substitute bound values like the mock.
- **`SQLDescribeParam` after `SQLExecDirect` is `HY010`.**
  The reference permits it (its `HY010` covers calls before either prepare or
  exec-direct), but the statement does not retain the directly executed text, so
  the host accepts the function only after a successful prepare. Deferred with
  the parameter-execution work.
- **A null `ParameterValuePtr` is a NULL/DAE parameter, not an unbind.** The
  reference allows a null value pointer when `*StrLen_or_IndPtr` is
  `SQL_NULL_DATA` or a data-at-execution marker; an ordinary indicator is
  `HY009`. Bindings are cleared with `SQLFreeStmt(SQL_RESET_PARAMS)` (or by
  setting the APD `SQL_DESC_COUNT` to 0), not by a null value pointer.
- **`SQLBindParameter` requires `StrLen_or_IndPtr` for input parameters.**
  The reference's `HY009` covers a null value pointer *and* a null indicator; it
  also permits a null indicator with a non-null value (the driver then assumes
  the value is non-NULL and character/binary data is null-terminated). This
  driver rejects the null indicator in both cases, because a NULL value could
  not otherwise be expressed. Deferred as a narrow deviation.
- **Output parameters and data-at-execution are `HYC00`/deferred.** The
  reference defines `SQL_PARAM_OUTPUT`/`SQL_PARAM_INPUT_OUTPUT` and the streamed
  kinds; this driver cannot return output values, so it reports "optional
  feature not implemented". A NULL value with a data-at-execution marker is
  accepted at bind, but `SQLParamData`/`SQLPutData` are not exported and
  execution reports `HYC00` before sending a request.
- **Parameter conversion covers a subset of the reference matrix.** The host
  converts character, fixed integer, approximate, bit, and timestamp C values
  to character, integer, approximate, bit, decimal (fixed integer C values
  only), and timestamp SQL targets. Text-to-decimal, text-to-timestamp,
  date/time targets, and binary values are `07006`/`HYC00`. The complete table
  is deferred in `docs/deferred.md`.
- **Driver-Manager-screened SQLSTATEs.** `07009`, `HY009`, and `HY105` are marked
  "(DM)" in the reference. The Driver Manager screens them before the driver for
  DM callers; the host also enforces them directly so direct-FFI callers see the
  same answer, as with the existing `HY095` `SQLGetFunctions` path.
