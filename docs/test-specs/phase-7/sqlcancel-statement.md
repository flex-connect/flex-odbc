# SQLCancel / SQLCancelHandle(SQL_HANDLE_STMT) (Phase 7)

Task: `7-sqlcancel-statement`. Branch: `feat/sqlcancel-statement`.
Frozen contract for `odbc-coder`; the architect owns this file.

The entrypoints are already exported. This task changes statement-cancel
behavior: a statement cancel that matches the host's in-flight record is sent
to the sidecar instead of being an advisory no-op. There is no deterministic
SQL Server capture for cancelling an in-flight execute or fetch, so this is a
**spec-only fixture**: no baseline scenario, no `REQUIRED_SCENARIOS` change, no
`test-data/expected/*` change, and no export-table change. The oracle is the
tests below (precedent: `docs/test-specs/phase-7/grpc-conformance.md`).

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcancel-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcancelhandle-function?view=sql-server-ver17

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### SQLCancelHandle

**Returns**

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

**SQLSTATE**

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by [SQLGetDiagRec](sqlgetdiagrec-function) in the argument *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | An asynchronously executing, statement-related function was called for one of the statement handles associated with the *Handle*, and *HandleType* was set to SQL\_HANDLE\_DBC. The asynchronous function was still executing when **SQLCancelHandle** was called. (DM) The *HandleType* argument was SQL\_HANDLE\_STMT; an asynchronously executing function was called on the associated connection handle; and the function was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for one of the statement handles associated with the *Handle* and *HandleType* was set to SQL\_HANDLE\_DBC, and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters.**SQLBrowseConnect** was called for *ConnectionHandle*, and returned SQL\_NEED\_DATA. This function was called before the browsing process completed. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY092 | Invalid attribute/option identifier | *HandleType* was set to SQL\_HANDLE\_ENV or SQL\_HANDLE\_DESC. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *Handle* does not support the function. |

**Argument rules**

- *HandleType* [Input] The type of the handle on which to cancel processing.
  Valid values are SQL\_HANDLE\_DBC or SQL\_HANDLE\_STMT.
- *Handle* [Input] The handle on which to cancel processing.
- "If *Handle* is not a valid handle of the type specified by *HandleType*,
  **SQLCancelHandle** returns SQL\_INVALID\_HANDLE."
- "If **SQLCancelHandle** is called with *HandleType* set to SQL\_HANDLE\_STMT,
  it can return any SQLSTATE that can be returned by the function
  **SQLCancel**."
- "If there are no operations in progress on *Handle* the call to
  **SQLCancelHandle** has no effect."
- "The Driver Manager maps a call to **SQLCancelHandle** to a call to
  **SQLCancel** when *HandleType* is SQL\_HANDLE\_STMT."
- Canceling a function on another thread: "The **SQLCancelHandle** return code
  indicates whether the driver processed the request, returning either
  SQL\_SUCCESS or SQL\_ERROR (no diagnostic information is returned). If
  processing on the original function is canceled, the original function
  returns SQL\_ERROR and SQLSTATE HY008 (Operation canceled)."
- "A call to **SQLCancelHandle** has no effect if the operation completed
  before **SQLCancelHandle** was able to cancel the operation."
- "If the cancel request is successful, **SQLCancelHandle** returns
  SQL\_SUCCESS. This does not mean that the original function was canceled; it
  indicates that the cancel request was processed."

### SQLCancel

**Returns**

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

**SQLSTATE**

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by [SQLGetDiagRec](sqlgetdiagrec-function) in the argument *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLCancel** function was called. (DM) Cancel operation failed because an asynchronous operation is in progress on a connection handle that is associated with *StatementHandle*. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY018 | Server declined cancel request | The server declined the cancel request. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

**Argument rules**

- *StatementHandle* [Input] Statement handle.
- **SQLCancel** can cancel: "A function running asynchronously on the
  statement. A function on a statement that needs data. A function running on
  the statement on another thread."
- "In ODBC 3.5, a call to **SQLCancel** when no processing is being done on the
  statement is not treated as **SQLFreeStmt** with the SQL\_CLOSE option, but
  has is no effect at all."
- Canceling a function on another thread: "Only SQL\_SUCCESS or SQL\_ERROR can
  be returned; no diagnostic information is returned. If the original function
  is canceled, it returns SQL\_ERROR and SQLSTATE HY008 (Operation canceled)."
- "If the function was successfully canceled, the return code is SQL\_ERROR and
  SQLSTATE HY008 (Operation canceled). If the function completed its normal
  processing, the return code is SQL\_SUCCESS or SQL\_SUCCESS\_WITH\_INFO if the
  function succeeded or SQL\_ERROR and a SQLSTATE other than HY008 (Operation
  canceled) if the function failed."

## Fixture scope and contract (architect-settled)

Wire-neutral: v1 envelope and `PROTOCOL_VERSION = 1` unchanged; `cancel = 30`
and `CancelRequest`/`CancelResponse` unchanged; no new message; no
`proto/*.proto` change. The `HelloResponse.supports_cancel` capability gate
stays.

`Session::plan_cancel` (`sdk/src/session.rs`) changes only its
`CancelTarget::Statement` arm: when the in-flight record matches the
`connection_id`/`statement_id` and the sidecar advertised `supports_cancel`, it
returns `CancelPlan::Send { target_request_id: record.request_id, deadline:
record.deadline }` instead of `CancelPlan::NoOperation`. Unchanged: no in-flight
record or a non-matching target is `CancelPlan::NoOperation` (`SQL_SUCCESS`, no
frame); a matching in-flight request with no advertised support is
`CancelPlan::Unsupported` (`SQL_ERROR`/`HYC00`, no frame); the at-most-one cancel
control slot stays (a concurrent cancel that cannot take the slot is advisory
`SQL_SUCCESS` with no frame).

Original call: the server SDK intercepts a cancel for any in-flight request and
answers the cancelled execute/fetch RPC with `OperationResponse`
`success=false`, `sql_state=HY008`; the host maps that to `SQL_ERROR`/`HY008`
on the statement. If the operation finished first, the original returns its
normal result.

Cancel call: `SQL_SUCCESS` when the sidecar acknowledges and reports success.
A missed acknowledgement is `SQL_ERROR`/`08001` with the gRPC per-request fate:
the transport aborts only the cancel RPC and the session stays usable. The
`CancelOutcome::Transport` arm of `sdk/src/odbc/ffi/cancel.rs` must not call
`env.shutdown()`; the transport marks a truly closed channel dead on its own.

## Scenarios

One line each; the parenthesized token is the required test location.

- `cancel_during_exec_direct` - a thread in `exec_direct` blocks; `cancel_handle(SQL_HANDLE_STMT, stmt)` returns `SQL_SUCCESS`, the original returns `SQL_ERROR`/`HY008`, and the session survives (`test-harness/tests/cancel.rs`).
- `cancel_during_execute` - a thread in `execute` on a prepared statement blocks; cancel succeeds, the original returns `HY008`, and the session survives (`test-harness/tests/cancel.rs`).
- `cancel_during_fetch` - `exec_direct` returns a page with `has_more`, then `fetch` blocks; cancel succeeds, the original `fetch` returns `HY008`, and the session survives (`test-harness/tests/cancel.rs`).
- `cancel_and_cancel_handle_share_the_statement_path` - `cancel(stmt)` and `cancel_handle(SQL_HANDLE_STMT, stmt)` each drive a matching in-flight statement cancel and produce the same result (`test-harness/tests/cancel.rs`).
- `the_original_call_reports_hy008_and_the_statement_diagnostics_carry_it` - after a cancelled execute/fetch the statement's `SQLGetDiagRec` carries `HY008`, and the connection and session remain usable (`test-harness/tests/cancel.rs`).
- `a_supported_statement_cancel_targets_the_in_flight_request` - `plan_cancel` returns `CancelPlan::Send` with the record's `request_id` and `deadline` for a matching statement (`sdk/src/session.rs`).
- `idle_or_non_matching_cancel_is_success_with_no_frame` - no in-flight record, or a different connection/statement, is `SQL_SUCCESS` and writes no cancel frame (`sdk/src/session.rs`, `sdk/abi-tests/tests/exports.rs`).
- `unsupported_statement_cancel_is_hyc00_without_a_frame` - a matching in-flight statement on a sidecar that did not advertise `supports_cancel` is `SQL_ERROR`/`HYC00`, writes no frame, and the original is unaffected (`sdk/src/session.rs`, `test-harness/tests/cancel.rs`).
- `a_concurrent_cancel_is_advisory_success_without_a_frame` - a second cancel that cannot take the one control slot is `SQL_SUCCESS` and writes no frame; only one cancel frame is sent (`sdk/src/session.rs`).
- `a_finished_operation_is_not_cancelled` - an operation that completes before the cancel takes effect returns its normal result and the cancel is `SQL_SUCCESS` (`test-harness/tests/cancel.rs`).
- `missed_statement_cancel_ack_is_08001_and_the_session_survives` - an unacknowledged cancel is `SQL_ERROR`/`08001`, the cancel RPC alone is aborted, the session stays live, and a later `exec_direct` succeeds (`sdk/src/sidecar.rs`, `test-harness/tests/cancel.rs`, `test-harness/tests/grpc_conformance.rs`).
- `invalid_and_unsupported_handle_types_are_unchanged` - a null/freed/bogus/wrong-type handle is `SQL_INVALID_HANDLE`; a valid `SQL_HANDLE_ENV`/`SQL_HANDLE_DESC` is `SQL_ERROR`/`HY092` (`sdk/abi-tests/tests/exports.rs`).

## Expected outcomes

| Call | Return | SQLSTATE | Wire / session |
|---|---|---|---|
| `cancel_handle(STMT)`, matching in-flight `exec_direct` | `SQL_SUCCESS` | none | one cancel frame; original `SQL_ERROR`/`HY008`; session alive |
| `cancel_handle(STMT)`, matching in-flight `execute` | `SQL_SUCCESS` | none | one cancel frame; original `SQL_ERROR`/`HY008`; session alive |
| `cancel_handle(STMT)`, matching in-flight `fetch` (page `has_more`) | `SQL_SUCCESS` | none | one cancel frame; original `SQL_ERROR`/`HY008`; session alive |
| `cancel(stmt)`, same matching target | same as `cancel_handle(STMT)`, statement path | none | one cancel frame |
| original execute/fetch after a winning cancel | `SQL_ERROR` | `HY008` on the statement | connection/session alive |
| original operation completed first | normal result | none | cancel `SQL_SUCCESS`, advisory |
| `cancel_handle(STMT)` idle, or non-matching connection/statement | `SQL_SUCCESS` | none | no cancel frame |
| `cancel_handle(STMT)`, matching in-flight, no `supports_cancel` | `SQL_ERROR` | `HYC00` | no frame; original unaffected |
| concurrent second cancel, control slot taken | `SQL_SUCCESS` | none | no frame (advisory) |
| missed cancel acknowledgement | `SQL_ERROR` | `08001` | only the cancel RPC aborted; later call succeeds; session alive |
| `cancel_handle(ENV)` / `cancel_handle(DESC)` valid handle | `SQL_ERROR` | `HY092` | no frame |
| null / freed / bogus / wrong-type handle | `SQL_INVALID_HANDLE` | none | no frame |

## Replay plan

- `DriverApi` methods needed: `cancel(stmt)` (new, calls the re-exported
  `SQLCancel`) in addition to the existing `cancel_handle(handle_type, handle)`;
  the existing `alloc_handle`, `set_env_attr`, `driver_connect`, `prepare`,
  `exec_direct`, `execute`, `fetch`, `get_data_bytes`, and `diagnostics` cover
  the rest.
- Replay test location and scenario filter:
  - Host unit tests: `sdk/src/session.rs` (`plan_cancel`), `sdk/src/sidecar.rs`
    (send, control slot, session fate).
  - SDK conformance against `test-harness/src/bin/mock_sidecar.rs`, in a new
    flat domain file `test-harness/tests/cancel.rs`; the mock gains hold modes
    beyond `cancel-hang` (for example `cancel-exec-direct`, `cancel-execute`,
    `cancel-fetch`) that hold the target operation, acknowledge a matching
    cancel, answer the original with `HY008`, and reject a non-matching cancel;
    a variant holds without advertising `supports_cancel`.
  - `test-harness/tests/grpc_conformance.rs` against the in-process TLS server
    SDK, which needs `Fetch` as a blockable `StubCall` and an `ExecDirect` reply
    carrying a `has_more` page for the fetch case.
  - `sdk/abi-tests/tests/exports.rs` keeps the invalid-handle and `HY092`
    assertions unchanged.
- `PENDING_REPLAY` entries this spec adds or removes: none. No scenario is
  added to `REQUIRED_SCENARIOS`, and no `PENDING_REPLAY` entry or golden list
  changes; no baseline JSON is touched.
- Assertions: direct return-code and SQLSTATE assertions on the handle
  (`diagnostics()`), the mock's request report to prove "no frame", and
  `live_connections()` for session fate. There is no `step_matches` because
  there is no captured baseline.

### Scenarios and replay classification

This spec adds no `ScenarioDefinition`; `replay`/`portability` do not apply.
Every scenario above is a host test, an SDK conformance test, or an ABI test, so
all are replayed green by the commands below. None is capture-only, DM-only, or
`PENDING_REPLAY`.

## Docs the coder updates

Do not edit these in the fixture commit; name them in the implementation.

- `docs/adr/0002-ipc-concurrency-cancellation.md` §4: retire the interim
  statement-cancel no-op; change the cancel-ack row/paragraph "`08001` after
  kill" to the gRPC per-request fate (cancel reports `08001`, the transport
  aborts only the cancel RPC, the session stays usable), and state that
  `SQLCancelHandle(STMT)` sends the cancel when the target matches and the
  sidecar advertised support.
- `docs/odbc-support.md`: the cancellation row moves from "statement cancel is
  an advisory no-op" to statement cancel sending `CancelRequest` with `HY008`
  on the original call.
- `docs/deferred.md`: the Rust, C#, and Java CSV backends stay non-interruptible;
  the server SDK makes the observable behavior `HY008` and discards the late
  result. Record that `.claude/rules/odbc-behavior.md` still describes statement
  cancel as a no-op and needs an interactive-session update.

## Conflicts / pending

- No reference/capture conflict: there is no capture for an in-flight cancel,
  and the reference is explicit that a successful cancel makes the original
  return `SQL_ERROR`/`HY008` (or its normal result if it finished first). The
  current no-op is an interim implementation choice, which this task replaces.
- `docs/test-specs/phase-7/grpc-conformance.md`'s "cancel acknowledgement
  failure still … tears down" predates this task; the ADR 0002 §4 amendment
  above supersedes it for the cancel-ack arm. Record the change when the ADR is
  amended.
