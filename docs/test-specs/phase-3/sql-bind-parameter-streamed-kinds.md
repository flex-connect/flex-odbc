# SQLBindParameter: the ODBC 3.8 streamed parameter kinds (Phase 3)

This is a spec-only fixture: it freezes the `SQLBindParameter` `InputOutputType`
contract for the two ODBC 3.8 streamed parameter kinds, `SQL_PARAM_INPUT_OUTPUT_STREAM`
(8) and `SQL_PARAM_OUTPUT_STREAM` (16). It is self-contained and does not edit
the phase-3 parent `docs/test-specs/phase-3/sql-bind-parameter.md` or any sibling.

The host already implements the frozen behavior, so this fixture adds no
implementation, test code, scenario, baseline, `REQUIRED_SCENARIOS` entry,
`PENDING_REPLAY` entry, wire message, mock, sample, export, or `.claude` change.
It freezes the contract and proposes the host-local unit tests a follow-up adds.
The behavior is green today and the proposed tests are green-once-written, not
red.

There is no new SQL Server capture and none is wanted: the capture tool's
legacy Driver Manager cannot drive the streamed kinds (it rejects them before
the driver sees the call), so the Microsoft reference is the sole oracle for the
host contract and the one existing capture records the deviation.

## Reference

- SQLBindParameter (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17
- Retrieving Output Parameters Using SQLGetData (develop-app, SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/retrieving-output-parameters-using-sqlgetdata?view=sql-server-ver17
- Frozen phase-3 parent spec this document extends without editing:
  `docs/test-specs/phase-3/sql-bind-parameter.md`.
- Frozen phase-3 sibling for structure and rigor:
  `docs/test-specs/phase-3/sql-bind-parameter-interval.md`.

## Reference digest

Verbatim from the SQLBindParameter page above. Do not paraphrase.

### Returns

"SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE."

### SQLSTATE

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

### InputOutputType argument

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

### BufferLength argument

"For streamed output or streamed input/output parameters, the *BufferLength*
argument is ignored because the buffer length is specified in **SQLGetData**."

### ParameterValuePtr argument

"The *ParameterValuePtr* argument points to a buffer that, when **SQLExecute** or
**SQLExecDirect** is called, contains the actual data for the parameter. The data
must be in the form specified by the *ValueType* argument. This argument sets the
SQL\_DESC\_DATA\_PTR field of the APD. An application can set the
*ParameterValuePtr* argument to a null pointer, as long as *\*StrLen\_or\_IndPtr*
is SQL\_NULL\_DATA or SQL\_DATA\_AT\_EXEC. (This applies only to input or
input/output parameters.)"

### Retrieving Streamed Output Parameters

"When an application sets *InputOutputType* to SQL\_PARAM\_INPUT\_OUTPUT\_STREAM
or SQL\_PARAM\_OUTPUT\_STREAM, the output parameter value must be retrieved by
one or more calls to **SQLGetData**. When the driver has a streamed output
parameter value to return to the application, it will return
SQL\_PARAM\_DATA\_AVAILABLE in response to a call to the following functions:
**SQLMoreResults**, **SQLExecute**, and **SQLExecDirect**. An application calls
**SQLParamData** to determine which parameter value is available."

"For more information about SQL\_PARAM\_DATA\_AVAILABLE and streamed output
parameters, see [Retrieving Output Parameters Using
SQLGetData](../develop-app/retrieving-output-parameters-using-sqlgetdata)."

## Contract

- **Values.** The Windows SDK `InputOutputType` values are `SQL_PARAM_INPUT` 1,
  `SQL_PARAM_INPUT_OUTPUT` 2, `SQL_PARAM_OUTPUT` 4, and the ODBC 3.8 streamed
  kinds `SQL_PARAM_INPUT_OUTPUT_STREAM` 8 and `SQL_PARAM_OUTPUT_STREAM` 16
  (`sdk/src/odbc/mod.rs:315-322`; the values-match-the-Windows-SDK comment is
  at 312-314; `SQL_PARAM_TYPE_UNKNOWN` 0 is a header constant at line 320, not
  an accepted bind kind).
- **Implemented kinds.** 1, 2, and 4 bind host-locally (`statement.rs:1637`).
- **Defined-but-unsupported kinds.** 8 and 16 are `SQL_ERROR`/`HYC00` with the
  message exactly "Optional feature not implemented: streamed parameters"
  (`statement.rs:1640-1647`). This is "a defined optional feature this driver
  does not implement," not "an invalid argument value."
- **Invalid kinds.** Every other value, including 0, 3, 5, 6, 7, 9, 17, 32, and
  -1, is `SQL_ERROR`/`HY105` with the message exactly "Invalid parameter type"
  (`statement.rs:1648-1651`).
- **Precedence.** After the handle/connection gate (`statement.rs:1608-1622`)
  the function clears diagnostics (`1623`) and checks, in order:
  1. `ParameterNumber < 1` -> `07009` (`1627-1630`);
  2. the kind match (`1636-1652`), which is where a streamed kind is `HYC00`;
  3. unknown `ValueType` -> `HY003` (`1654-1661`);
  4. unknown `ParameterType` -> `HY004` (`1662-1669`);
  5. both `ParameterValuePtr` and `StrLen_or_IndPtr` null -> `HY009`
     (`1679-1686`);
  6. negative `BufferLength` -> `HY090` (`1687-1691`);
  7. unrepresentable mapped `ColumnSize` and negative mapped `DecimalDigits` ->
     `HY104` (`1700-1722`);
  8. a null value pointer whose indicator is not a NULL/default/DAE marker ->
     `HY009` (`1729-1745`).

  Therefore a streamed kind is `HYC00` regardless of the validity of every later
  argument; only `ParameterNumber < 1` (which precedes the kind) outranks it.
- **State.** The kind match returns before the `ParameterBinding` store
  (`1747-1761`) and before the APD `SQL_DESC_COUNT` grows, so a streamed-kind
  call leaves an earlier binding for that number unchanged and does not grow the
  APD count. `stmt.diags.clear()` still replaced the handle's previous records.
- **Host-local.** This contract is decided entirely in `SQLBindParameter`; the
  doc comment at `statement.rs:1570-1593` states the streamed kinds are
  `SQL_ERROR`/`HYC00` and that binding is APD state with no sidecar request.
- **The reference settles the ABI, not a v1 implementation duty.** The
  reference defines the two kinds and their streaming retrieval model (the
  `SQLBindParameter` digest above). It does not require an ODBC 3.5 driver to
  implement an ODBC 3.8 optional feature, and it does not prescribe the SQLSTATE
  a driver returns when it declines one; see decision (a).

## Frozen wire scope

- This contract is host-local. No request is sent at bind time for any kind; the
  existing host-local test `bind_parameter_is_host_local_across_bind_rebind_and_null`
  (`test-harness/tests/statement_bind_parameter.rs:64-102`) asserts the sidecar
  sees no frame across bind, rebind, and a null bind.
- A streamed-kind bind fails before the binding is stored and before any later
  execute could snapshot it, so the parameter's kind never reaches the wire.
- No proto message, mock sidecar, sample, capability bit, or sidecar-side
  behavior changes. No `SQLGetData`-in-parts, `SQL_PARAM_DATA_AVAILABLE`, or
  `SQLParamData` token work is introduced; those belong to the deferred future
  slice in decision (e), not this fixture.

## Conformance cases

Host-local SDK cases, not baseline captures. One row per case. "Frame" says
whether the mock must receive a request; a bind never sends one, and a rejected
bind stores nothing, so every row is "no". Case names are proposed; they go in
the existing `mod tests` of `sdk/src/odbc/ffi/statement.rs` (starts at 8512).

| Case | API | Input | Expected | Frame |
| --- | --- | --- | --- | --- |
| `bind_parameter_streamed_kinds_are_hyc00` | `SQLBindParameter` | parameter 1, kind 8 then 16, `SQL_C_CHAR`/`SQL_VARCHAR`, valid buffer and indicator | `SQL_ERROR`; first SQLSTATE `HYC00`; message "Optional feature not implemented: streamed parameters"; native 0; `bound_parameters()` empty; APD `record_count()` 0 | no |
| `bind_parameter_streamed_kind_leaves_an_earlier_binding_unchanged` | `SQLBindParameter` | bind parameter 1 as `SQL_PARAM_INPUT` (success), then rebind 1 as 8 then 16; bind parameter 2 as 8 | `HYC00` each; the parameter 1 record still has the input `value_type`/`parameter_type`/`parameter_kind`; parameter 2 adds nothing, so `record_count()` stays 1 | no |
| `bind_parameter_streamed_kind_precedes_value_and_length_checks` | `SQLBindParameter` | kind 8 with `ValueType` 9999; `ParameterType` 9999; `BufferLength` -1; indicator `-2` (DAE); null value pointer; and `ParameterNumber` 0 | `HYC00` for the five kind-bearing rows (not `HY003`/`HY004`/`HY090`/`HY009`); `07009` for parameter number 0 | no |
| `bind_parameter_invalid_kind_is_hy105_for_every_non_streamed_unknown_value` | `SQLBindParameter` | kinds 0, 3, 5, 6, 7, 9, 17, 32, -1 | `SQL_ERROR`/`HY105`, message "Invalid parameter type", native 0 each; assert 8 and 16 never take this path | no |
| `bind_parameter_streamed_kind_is_host_local` (optional) | harness-level property | the streamed-kind calls above against the mock | the sidecar request count is unchanged (bind-time no-frame) | no |

## Expected outcomes

| Call | Return | SQLSTATE | Source |
| --- | --- | --- | --- |
| `SQLBindParameter(kind = 1, 2, or 4, valid arguments)` | `SQL_SUCCESS` | — | implemented kinds (`statement.rs:1637`) |
| `SQLBindParameter(kind = 8, any later arguments)` | `SQL_ERROR` | `HYC00` | defined optional feature, unimplemented (`statement.rs:1640-1647`) |
| `SQLBindParameter(kind = 16, any later arguments)` | `SQL_ERROR` | `HYC00` | defined optional feature, unimplemented (`statement.rs:1640-1647`) |
| `SQLBindParameter(kind = 0, 3, 5, 6, 7, 9, 17, 32, or -1)` | `SQL_ERROR` | `HY105` | not a defined kind (`statement.rs:1648-1651`) |
| `SQLBindParameter(kind = 8, ParameterNumber = 0)` | `SQL_ERROR` | `07009` | the parameter-number check precedes the kind (`statement.rs:1627-1630`) |
| `SQLBindParameter(kind = 8, ValueType = 9999)` | `SQL_ERROR` | `HYC00` | the kind check precedes `HY003` (`1636-1661`) |
| `SQLBindParameter(kind = 8, ParameterType = 9999)` | `SQL_ERROR` | `HYC00` | the kind check precedes `HY004` (`1636-1669`) |
| `SQLBindParameter(kind = 8, BufferLength < 0)` | `SQL_ERROR` | `HYC00` | the kind check precedes `HY090` (`1636-1691`) |
| `SQLBindParameter(kind = 8, ParameterValuePtr null and StrLen_or_IndPtr null)` | `SQL_ERROR` | `HYC00` | the kind check precedes `HY009` (`1636-1686`) |
| `SQLBindParameter(kind = 8, ParameterValuePtr null, indicator -2)` | `SQL_ERROR` | `HYC00` | the kind check precedes the null-value indicator read (`1636-1745`) |
| rebind parameter 1 from a successful kind 1 to kind 8, then 16 | `SQL_ERROR` | `HYC00` | the match returns before the APD store (`1636-1761`) |
| bind parameter 2 with kind 8 after parameter 1 is bound | `SQL_ERROR` | `HYC00` | `SQL_DESC_COUNT` stays 1 (`1636-1761`) |

## Host-local unit-test contract

These are direct Rust unit tests, not replay scenarios. They go in the existing
`mod tests` of `sdk/src/odbc/ffi/statement.rs` (8512). Cite the real helpers:
`connected_statement` (8600), `free_connected_statement` (8611), `bind_parameter`
(8627), and `first_sql_state` (8653). `bind_parameter` hardcodes parameter number
1 and `SQL_PARAM_INPUT` (`8639-8643`), so these tests call `SQLBindParameter`
directly (as the surrounding tests do) or add a local helper taking the kind and
parameter number. Read diagnostics through
`handles::get_stmt(stmt).diags.records()`; `DiagRecord.message` and
`DiagRecord.native_error` are public (`sdk/src/odbc/diag.rs:19-25`). Read state
through `handles::get_stmt(stmt).effective_apd()`
(`sdk/src/odbc/handles/statement.rs:686`), `.bound_parameters()`
(`sdk/src/odbc/descriptor.rs:1248`), and `.record_count()`
(`descriptor.rs:1147`). A `ParameterBinding` carries `value_type`,
`parameter_type`, and `parameter_kind` (`descriptor.rs:296-314`).

State today: **green once written** — the behavior exists; these tests are not
red. The existing conformance tests already pin the values and the two SQLSTATEs
(`test-harness/tests/statement_bind_parameter.rs:103-238`: the tuple assertion
over `(1, 2, 4, 8, 16)`, the `HY105` assertion for an invalid kind, and the `HYC00`
loop for the streamed kinds); the follow-up adds the host-local unit tests below.

| Proposed test | Input | Expected | State today |
| --- | --- | --- | --- |
| `bind_parameter_streamed_kinds_are_hyc00` | parameter 1 with kind 8, then 16; valid buffer/indicator | `SQL_ERROR`, first SQLSTATE `HYC00`, message exactly "Optional feature not implemented: streamed parameters", native 0; `bound_parameters()` empty; `record_count()` 0 | green once written |
| `bind_parameter_streamed_kind_leaves_an_earlier_binding_unchanged` | bind parameter 1 as kind 1 (success); rebind 1 as 8 then 16; bind parameter 2 as 8 | `HYC00` each; the parameter 1 record still has the input `value_type`/`parameter_type`/`parameter_kind`; `record_count()` stays 1 | green once written |
| `bind_parameter_streamed_kind_precedes_value_and_length_checks` | kind 8 with `ValueType` 9999; `ParameterType` 9999; `BufferLength` -1; indicator -2; null value pointer; `ParameterNumber` 0 | `HYC00` five times (not `HY003`, `HY004`, `HY090`, or `HY009`); `07009` for parameter 0 | green once written |
| `bind_parameter_invalid_kind_is_hy105_for_every_non_streamed_unknown_value` | kinds 0, 3, 5, 6, 7, 9, 17, 32, -1 | `HY105`, message "Invalid parameter type", native 0; 8 and 16 never `HY105` | green once written |
| `bind_parameter_streamed_kind_is_host_local` (optional) | the streamed calls against the mock | no sidecar frame (bind-time no-frame) | covered today by `bind_parameter_is_host_local_across_bind_rebind_and_null`; classify as host-local/bind-time no-frame, not a direct unit test |

## Replay plan

- **DriverApi methods needed:** none new. The contract is entirely inside the
  existing `SQLBindParameter`; no entrypoint, wire message, wide form, or mock
  change.
- **Replay test location and scenario filter:** direct SDK unit tests in
  `sdk/src/odbc/ffi/statement.rs`, plus the optional harness-level no-frame
  property. No `--replay` filter and no `ScenarioDefinition` are added.
- **`PENDING_REPLAY` entries this spec adds or removes:** none. The existing
  `bind_parameter_streamed_output_kinds` stays in `PENDING_REPLAY`
  (`test-harness/src/function_baseline_replay.rs:531-534`) with its current
  reason: the legacy SQLSRV32 Driver Manager rejects the kinds with `HY105`
  while the host reports `HYC00` (see `docs/deferred.md:3137-3171`). This fixture
  changes no baseline, `REQUIRED_SCENARIOS`, or `PENDING_REPLAY` entry.
- **Classification (existing scenario):** `bind_parameter_streamed_output_kinds`
  in `test-data/expected/function-baselines.json` (entry at line 107044) is
  `replay: flex`, `portability: portable`, and is listed in
  `REQUIRED_SCENARIOS` (`test-harness/src/function_baselines.rs:606`). Outcome:
  `PENDING_REPLAY`, unchanged, because the capture is the deviation and the host
  follows the reference. No new scenario exists here, so there is no new
  `replay`/`portability` value to classify.
- **Scenario/case outcomes:** the four proposed unit-test cases are green once
  written; the optional no-frame case is a harness-level property already
  covered. The one existing baseline scenario is and remains `PENDING_REPLAY`.
- **Assertions:** a streamed kind asserts `SQL_ERROR`, exact first SQLSTATE, exact
  diagnostic message, and native 0; the state cases assert the unchanged
  `ParameterBinding` fields and `record_count()`; the precedence case asserts
  each later argument is outranked; the invalid-kind case asserts `HY105` for
  every listed value and asserts 8/16 never reach it.
- **Mock observability:** none required; no request is sent at bind time.
- **Validation:** after the follow-up,
  `cargo test -q -p flex-odbc --lib -- --test-threads=1` (PowerShell). This
  fixture changes no code, so it runs no test.

## Resolved decisions

- **(a) Frozen v1 posture: `HYC00` is a documented deviation, not an open
  ambiguity.** Keep `HYC00` for the streamed kinds. The conformance target is
  ODBC 3.5; the streamed kinds are ODBC 3.8 additions; the roadmap Phase 3
  ledger's deferred list (`docs/roadmap.md:93`, `931`) and
  `docs/deferred.md:3137-3171` already defer them; and the reference settles the
  ABI but does not require an ODBC 3.5 driver to implement a 3.8 optional
  feature. `HYC00` is the appropriate "defined optional feature not implemented"
  state and is preferable to `HY105`, which would misreport a defined value as
  invalid. The legacy SQLSRV32 Driver Manager's `HY105` is the capture
  deviation, recorded and kept out of the host expectation.
- **(b) `HY105` covers every non-streamed unknown value, including 0.** The
  reference's `InputOutputType` list is 1, 2, 4, 8, 16. `SQL_PARAM_TYPE_UNKNOWN`
  (0) is a Windows SDK constant (`sdk/src/odbc/mod.rs:320`) but is not an
  accepted bind kind; the host returns `HY105` for it and for every other value
  outside the list.
- **(c) The kind check sits after `07009` and before every value/length check.**
  `ParameterNumber < 1` is `07009`; the streamed kind is `HYC00` regardless of
  `ValueType`, `ParameterType`, `BufferLength`, the indicator, or the value
  pointer. This ordering matches the reference's own precedence for the DM-owned
  `07009` and the host's frozen `HY105`/`HYC00` split.
- **(d) A failed streamed-kind bind leaves state unchanged.** The match returns
  before the APD/IPD store and before `SQL_DESC_COUNT` grows, so an earlier
  binding for that number survives and no new record appears.
- **(e) The alternative is a deferred future slice with its own queue task.**
  Implementing the streamed kinds requires streamed output retrieval through
  `SQLGetData` in parts plus `SQL_PARAM_DATA_AVAILABLE`/`SQLParamData` token
  handling (and data-at-execution input for `SQL_PARAM_INPUT_OUTPUT_STREAM`), as
  the reference's "Retrieving Streamed Output Parameters" section describes.
  That is a wire/capability design and a separate queue task; scheduling it is an
  owner/product decision if it is ever wanted. It is not required by this
  fixture and is not scheduled.

## Conflicts / pending

- **Capture deviation (recorded, not open).** `bind_parameter_streamed_output_kinds`
  binds parameter 1 as kind 8 and parameter 2 as kind 16 with
  `SQL_C_CHAR`/`SQL_VARCHAR`(20) and indicator -2; the legacy SQLSRV32 Driver
  Manager returns `SQL_ERROR`/`HY105` "Invalid parameter type" before the driver
  sees the call, whereas the reference defines the kinds and the host returns
  `HYC00`. The deviation is recorded at `docs/deferred.md:3137-3171`, the
  scenario is `PENDING_REPLAY` at
  `test-harness/src/function_baseline_replay.rs:531-534`, and it is required at
  `test-harness/src/function_baselines.rs:606`. This fixture changes none of
  those.
- **No new capture.** The capture tool's legacy Driver Manager cannot drive the
  streamed kinds, so this fixture adds no scenario, baseline,
  `REQUIRED_SCENARIOS`, or `PENDING_REPLAY` entry; the reference is the sole
  oracle for the host contract.
- **The `.claude` rule needs no change.** `.claude/rules/odbc-behavior.md`'s
  SQLBindParameter bullet already states that only the ODBC 3.8 streamed kinds
  are defined but unsupported (`HYC00`) and any other value is `HY105`, which
  matches this fixture. No `.claude/` edit is proposed.
- **Parent and sibling specs remain unchanged.** The parent
  `sql-bind-parameter.md` is owned by lane-1's in-flight tasks; this document is
  self-contained and does not edit it.
