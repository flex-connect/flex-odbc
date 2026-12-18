# Cancelling an in-progress connect (Phase 8)

Tasks: `8-auth-cancel-connect-contract` (this contract, lane 2) and
`8-auth-cancel-connect` (implementation, lane 1), amended by
`8-oauth-sidecar-config` (owner decision 2026-12-17: the sidecar is the
admin-configured source of truth for OAuth2 provider and client configuration).
Frozen contract for the coder; the architect owns this file.

Normative sources: ADR 0009 decisions 7 and 11, ADR 0002 decision 4, the
`SQLCancelHandle` and `SQLDriverConnect` reference pages below, and the ODBC
error-code appendix. The Microsoft reference decides the observable and the
SQLSTATE; ADR 0009 decides the host policy where the reference leaves the
driver a choice.

There is no SQL Server capture for this contract and no baseline change.
`task-tester` is not applicable: no scenario, `REQUIRED_SCENARIOS` entry, or
replay assertion exists. The oracle is the host unit, ABI, and SDK-conformance
tests named under [Required tests](#required-tests). No
`function-baselines.json` / `query-baselines.json`, `test-data/expected/*`,
`REQUIRED_SCENARIOS`, export-table, or proto change is part of either task.

## Reference digest

Verbatim from the pages below. Do not paraphrase.

- `SQLCancelHandle`:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcancelhandle-function?view=sql-server-ver17
- `SQLDriverConnect`:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17
- ODBC error codes (Appendix A):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/appendix-a-odbc-error-codes?view=sql-server-ver17

### `SQLCancelHandle` — conformance and summary

> **Conformance** Version Introduced: ODBC 3.8 Standards Compliance: None
>
> It is expected that most ODBC 3.8 (and later) drivers will implement this
> function. If a driver does not, a call to **SQLCancelHandle** with a
> connection handle in the *Handle* parameter will return SQL\_ERROR with a
> SQLSTATE of IM001 and message 'Driver does not support this function'' A call
> to **SQLCancelHandle** with a statement handle as the *Handle* parameter will
> be mapped to a call to **SQLCancel** by the Driver Manager and can be
> processed if the driver implements **SQLCancel**. An application can use
> **SQLGetFunctions** to determine if a driver supports **SQLCancelHandle**.
>
> **Summary** **SQLCancelHandle** cancels the processing on a connection or
> statement. The Driver Manager maps a call to **SQLCancelHandle** to a call to
> **SQLCancel** when *HandleType* is SQL\_HANDLE\_STMT.

### `SQLCancelHandle` — argument rules

> *HandleType* [Input] The type of the handle on which to cancel processing.
> Valid values are SQL\_HANDLE\_DBC or SQL\_HANDLE\_STMT.
>
> *Handle* [Input] The handle on which to cancel processing.
>
> If *Handle* is not a valid handle of the type specified by *HandleType*,
> **SQLCancelHandle** returns SQL\_INVALID\_HANDLE.

### `SQLCancelHandle` — Returns

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### `SQLCancelHandle` — diagnostics

> When **SQLCancelHandle** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
> associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
> *HandleType* of SQL\_HANDLE\_STMT and a statement handle *Handle* or a
> *HandleType* of SQL\_HANDLE\_DBC and a connection handle *Handle*.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by [SQLGetDiagRec](sqlgetdiagrec-function) in the argument \*\*MessageText\* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | An asynchronously executing, statement-related function was called for one of the statement handles associated with the *Handle*, and *HandleType* was set to SQL\_HANDLE\_DBC. The asynchronous function was still executing when **SQLCancelHandle** was called. (DM) The *HandleType* argument was SQL\_HANDLE\_STMT; an asynchronously executing function was called on the associated connection handle; and the function was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for one of the statement handles associated with the *Handle* and *HandleType* was set to SQL\_HANDLE\_DBC, and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters.**SQLBrowseConnect** was called for *ConnectionHandle*, and returned SQL\_NEED\_DATA. This function was called before the browsing process completed. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY092 | Invalid attribute/option identifier | *HandleType* was set to SQL\_HANDLE\_ENV or SQL\_HANDLE\_DESC. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *Handle* does not support the function. |

> If **SQLCancelHandle** is called with *HandleType* set to SQL\_HANDLE\_STMT,
> it can return any SQLSTATE that can be returned by the function
> **SQLCancel**.

### `SQLCancelHandle` — connection comments

> If there are no operations in progress on *Handle* the call to
> **SQLCancelHandle** has no effect.
>
> **SQLCancelHandle** on a connection handle can cancel the following types of
> processing:
>
> - A function running asynchronously on the connection.
> - A function running on the connection handle on another thread.
>
> When **SQLCancelHandle** is called to cancel a function running
> asynchronously in a connection, diagnostic records posted by
> **SQLCancelHandle** are appended to those returned by the operation being
> canceled; **SQLCancelHandle** does not return diagnostic records, however,
> when canceling a function running on a connection on another thread.

#### Canceling Connection-Related Asynchronous Processing

> If a function returns SQL\_STILL\_EXECUTING, an application can call
> **SQLCancelHandle** to cancel the operation. If the cancel request is
> successful, **SQLCancelHandle** returns SQL\_SUCCESS. This does not mean that
> the original function was canceled; it indicates that the cancel request was
> processed. The driver and data source determine when or if the operation is
> canceled. The application must continue to call the original function until
> the return code is not SQL\_STILL\_EXECUTING. If the original function was
> canceled, the return code is SQL\_ERROR and SQLSTATE HY008 (Operation
> canceled). If the original function completed its normal processing (was not
> canceled), the return code is SQL\_SUCCESS or SQL\_SUCCESS\_WITH\_INFO, or
> SQL\_ERROR and a SQLSTATE other than HY008 (Operation canceled), if the
> original function failed.

#### Canceling Functions Executing on Another Thread

> In a multithread application, the application can cancel an operation that is
> running on another thread. To cancel the operation, the application calls
> **SQLCancelHandle** with the handle used by the function, but on a different
> thread. The driver and operating system determine how the operation is
> canceled. The **SQLCancelHandle** return code indicates whether the driver
> processed the request, returning either SQL\_SUCCESS or SQL\_ERROR (no
> diagnostic information is returned). If processing on the original function
> is canceled, the original function returns SQL\_ERROR and SQLSTATE HY008
> (Operation canceled).
>
> If a function is being executed when **SQLCancelHandle** is called on another
> thread to cancel the function, it is possible for the function to succeed and
> return SQL\_SUCCESS before the cancel can take effect. A call to
> **SQLCancelHandle** has no effect if the operation completed before
> **SQLCancelHandle** was able to cancel the operation.

### `SQLDriverConnect` — Returns

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA, SQL\_ERROR,
> SQL\_INVALID\_HANDLE, or SQL\_STILL\_EXECUTING.

### `SQLDriverConnect` — cancellation-relevant SQLSTATE rows

The complete table is on the reference page; the rows this contract relies on
are reproduced verbatim.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 08002 | Connection name in use | (DM) The specified *ConnectionHandle* had already been used to establish a connection with a data source, and the connection was still open. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was attempting to connect failed before the **SQLDriverConnect** function completed processing. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *ConnectionHandle*. The function was called, and before it completed execution, the [SQLCancelHandle function](sqlcancelhandle-function) was called on the *ConnectionHandle*, and then the **SQLDriverConnect** function was called again on the *ConnectionHandle*. Or, the **SQLDriverConnect** function was called, and before it completed execution, **SQLCancelHandle** was called on the *ConnectionHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) Another asynchronously executing function (not **SQLDriverConnect**) was called for the *ConnectionHandle* and was still executing when the **SQLDriverConnect** function was called. |
| HY110 | Invalid driver completion | (DM) The value specified for the argument *DriverCompletion* was not equal to SQL\_DRIVER\_PROMPT, SQL\_DRIVER\_COMPLETE, SQL\_DRIVER\_COMPLETE\_REQUIRED, or SQL\_DRIVER\_NOPROMPT. (DM) Connection pooling was enabled, and the value specified for the argument *DriverCompletion* was not equal to SQL\_DRIVER\_NOPROMPT. |
| IM007 | No data source or driver specified; dialog prohibited | No data source name or driver was specified in the connection string, and *DriverCompletion* was SQL\_DRIVER\_NOPROMPT. |

### `SQLDriverConnect` — dialog and `NOPROMPT` rules

> If the user cancels a dialog box presented by the Driver Manager or the
> driver, **SQLDriverConnect** returns SQL\_NO\_DATA.

Driver Guidelines, completion modes:

> - SQL\_DRIVER\_PROMPT: The driver displays a dialog box, using the values
>   from the connection string and system information (if any) as initial
>   values. When the user exits the dialog box, the driver connects to the data
>   source. It also constructs a connection string from the value of the **DSN**
>   or **DRIVER** keyword in \*\*InConnectionString* and the information returned
>   from the dialog box. It places this connection string in the
>   \*\*OutConnectionString* buffer.
> - SQL\_DRIVER\_COMPLETE or SQL\_DRIVER\_COMPLETE\_REQUIRED: If the connection
>   string contains enough information, and that information is correct, the
>   driver connects to the data source and copies \*\*InConnectionString* to
>   \*\*OutConnectionString*. If any information is missing or incorrect, the
>   driver takes the same actions as it does when *DriverCompletion* is
>   SQL\_DRIVER\_PROMPT, except that if *DriverCompletion* is
>   SQL\_DRIVER\_COMPLETE\_REQUIRED, the driver disables the controls for any
>   information not required to connect to the data source.
> - SQL\_DRIVER\_NOPROMPT: If the connection string contains enough information,
>   the driver connects to the data source and copies \*\*InConnectionString* to
>   \*\*OutConnectionString*. Otherwise, the driver returns SQL\_ERROR for
>   **SQLDriverConnect**.

### Reference-gap notes (not conflicts)

- The reference offers two connection-cancellation paths: asynchronous
  processing (`SQL_STILL_EXECUTING` after `SQL_ATTR_ASYNC_ENABLE`) and a
  function running on the connection handle on another thread. v1 uses only
  the another-thread path; asynchronous connect stays `HYC00`, as decision 11
  records. This is a host choice between two permitted paths, not a deviation.
- The reference says a driver that does not implement `SQLCancelHandle` at all
  answers a DBC call with `SQL_ERROR`/`IM001`. The host does implement it; a
  sidecar that did not advertise `supports_cancel` instead makes an in-flight
  cancel `SQL_ERROR`/`HYC00` with no frame, the existing ADR 0002 capability
  policy. That is a support failure, not the cancelled-connect observable.
- The reference says a user-cancelled completion dialog makes
  `SQLDriverConnect` return `SQL_NO_DATA`. The OAuth2 consent wait is not an
  ODBC completion dialog, so ADR 0009 decision 7 maps a local cancellation to
  `SQL_ERROR`/`HY008`; the two rules address different prompts.
- `SQLCancelHandle` is an ODBC 3.8 function. The host already exports it and
  `SQLGetFunctions` reports it (ADR 0002); this contract extends its DBC form to
  the connect window.

## Decision (ADR 0009 decision 11)

The host supports `SQLCancelHandle(SQL_HANDLE_DBC, dbc)` from a second thread
while `SQLConnect` or `SQLDriverConnect` is running on the same DBC. The
reference permits this without asynchronous execution: a connection-handle
cancel may cancel "a function running on the connection handle on another
thread", and `SQLDriverConnect` names the another-thread path in its `HY008`
row. Asynchronous connect is therefore not required for v1 and remains
unsupported.

1. **Scope.** The DBC form cancels a connect in progress on that DBC. With no
   connect in progress it has no effect and returns `SQL_SUCCESS`; it never
   writes a frame in that case. The decision does not change ADR 0002's
   behavior for a DBC cancel that matches another in-flight request on the
   connection.
2. **Observable.** When the cancel wins, the original connect returns
   `SQL_ERROR`/`HY008` and the DBC remains allocated and disconnected. The
   cancel call returns `SQL_SUCCESS`. On the another-thread path the reference
   returns "either SQL_SUCCESS or SQL_ERROR (no diagnostic information is
   returned)"; the host returns `SQL_SUCCESS` when it processed the request and
   posts no diagnostic on the DBC. The original connect owns the `HY008`
   record.
3. **Race.** Cancellation is advisory. If the connect completes before the
   cancel is observed, the cancel has no effect and returns `SQL_SUCCESS`, and
   the connect's own result stands. A connect that returns `SQL_SUCCESS` is
   never later reported as cancelled. A cancel that arrives after the connect
   returned is an idle cancel.
4. **Cancellable windows.**
   - The host-side consent and token-acquisition wait (authorization-code
     loopback, device-code polling, any refresh performed inside connect) is
     host-local: the cancel wakes the wait and abandons the acquisition with no
     sidecar frame. It needs no `supports_cancel`.
   - A sidecar round trip before the connection opens (`auth_config`, then
     `connect`) uses the existing out-of-band `CancelRequest` and ADR 0002's
     deadline and capability rules. Without `HelloResponse.supports_cancel` it
     is `SQL_ERROR`/`HYC00` with no frame, and the original call keeps its own
     deadline.
5. **`NOPROMPT` and `SQLConnect`.** `SQL_DRIVER_NOPROMPT` and `SQLConnect` never
   run an interactive wait (decision 7), so only the sidecar round-trip window
   applies. Cancellation never turns a prohibited prompt into an allowed one,
   and their existing SQLSTATEs (`28000` when interactive consent is required,
   `IM007`) are unchanged.
6. **Sidecar connection fate.** The sidecar `connection_id` is allocated by
   `SQLAllocHandle(SQL_HANDLE_DBC)`'s `alloc_connect`, before any connect. A
   cancel during the host-side wait happens before `ConnectRequest` is sent:
   no data-source connection exists, the sidecar connection stays allocated,
   and the DBC stays usable. A later connect on the same DBC reuses the same
   `connection_id`, and `SQLFreeHandle(SQL_HANDLE_DBC)` still sends
   `free_connect`. A cancel that interrupts an in-flight `ConnectRequest` is
   handled by the sidecar (ADR 0002 decision 5): the cancel hook aborts the
   connect and the reply reports `HY008`; the host marks the DBC disconnected.
   The host sends no `disconnect` and no `free_connect` for a cancelled connect,
   and never leaves the DBC marked connected.
7. **Thread safety.** One connect may run per DBC (ODBC function sequence). The
   cancel is out of band and never takes the data round-trip slot. The host
   records the DBC's connect-in-progress state before any configuration,
   consent, or wire work and clears it before the connect returns; the cancel
   observes and signals that state. The cancel must not clear or append the
   DBC's diagnostic records while a connect is in progress; the connect's
   diagnostics are its own. Concurrent cancels on different DBCs are
   independent. At most one connect cancel is outstanding per session, matching
   ADR 0002's single cancel control slot.
8. **Unchanged.** `SQL_ATTR_ASYNC_ENABLE` on remains `HYC00`,
   `SQL_STILL_EXECUTING` is never returned, `SQLCancelHandle` on an
   environment or descriptor handle remains `HY092`, an invalid handle remains
   `SQL_INVALID_HANDLE`, and no proto message or export is added.

## Observable and SQLSTATE matrix

| Situation | Original connect | `SQLCancelHandle(DBC)` |
| --- | --- | --- |
| Cancel wins during the host-side consent wait | `SQL_ERROR`/`HY008`; no `ConnectRequest` sent | `SQL_SUCCESS`, no frame, no diagnostic |
| Cancel wins during an in-flight `auth_config` or `connect` | `SQL_ERROR`/`HY008` | `SQL_SUCCESS` (ADR 0002) |
| Connect finishes first | normal result, DBC connected on success | `SQL_SUCCESS` (advisory) |
| No connect in progress | unchanged | `SQL_SUCCESS`, no frame |
| In-flight sidecar round trip, no `supports_cancel` | own deadline result | `SQL_ERROR`/`HYC00`, no frame |
| Cancel acknowledgement timeout or transport failure | own deadline or transport SQLSTATE (ADR 0002) | `SQL_ERROR`/`08001` |
| `SQL_DRIVER_NOPROMPT` / `SQLConnect` without interactive consent | `SQL_ERROR`/`28000` (decision 7) | `SQL_SUCCESS`, advisory |
| Invalid handle or handle type | n/a | `SQL_INVALID_HANDLE`; `HY092` for ENV/DESC |

## Required tests

The lane-1 implementation adds host tests; the names below are the frozen
contract. Bounded waits only (short sidecar provider `interactive_timeout_ms`,
0 = default 300000, and `ipc.timeout.ms`), no real browser, no real network,
and `--test-threads=1` for tests that mutate process-global environment or the
mock.

### Unit (`sdk/src/**`)

- `a_db_cancel_interrupts_the_authorization_code_consent_wait`: a
  `SQLDriverConnect` on a second thread with a blocking/scripted consent seam;
  a DBC cancel makes the connect return `SQL_ERROR`/`HY008`, the cancel
  `SQL_SUCCESS`, and the DBC `connected == false`.
- `a_db_cancel_interrupts_device_code_polling`: the same observable for the
  device-code wait.
- `a_db_cancel_before_connect_request_sends_no_connect`: the mock records no
  `request connect`, and a later connect on the same DBC succeeds with the same
  `connection_id`.
- `a_db_cancel_that_loses_the_race_leaves_the_connect_successful`: the connect
  completes first; the cancel is advisory `SQL_SUCCESS` and the DBC stays
  connected.
- `a_db_cancel_with_no_connect_in_progress_is_advisory_success`: no frame, no
  diagnostic, `SQL_SUCCESS`.
- `a_db_cancel_during_an_auth_config_round_trip_maps_support`: `HY008` when the
  sidecar advertises `supports_cancel`; `HYC00` when it does not; the original
  connect keeps its deadline in the unsupported case.
- `a_db_cancel_does_not_write_connect_diagnostics`: the cancel thread adds no
  record; the `HY008` record is the connect's.
- `sqlconnect_and_noprompt_do_not_open_a_consent_wait`: cancellation during
  their sidecar round trip cannot produce a prompt; their existing SQLSTATEs
  are unchanged.

### ABI (`sdk/abi-tests/tests/`)

- `cancel_handle_interrupts_a_hung_connect_through_the_dll`: load
  `flex_odbc.dll`, start `SQLDriverConnect` on a second thread against a mock
  whose connect hangs with `supports_cancel`, call
  `SQLCancelHandle(SQL_HANDLE_DBC, dbc)` from the test thread, and assert
  `SQL_SUCCESS` on the cancel and `SQL_ERROR`/`HY008` through `SQLGetDiagRec`
  on the original call; the DBC stays allocated.

### SDK conformance (`test-harness/tests/`)

- `connection_cancel_interrupts_an_in_flight_connect`: the mock sidecar's
  connect-hang mode observes `CancelRequest` and the original call reports
  `HY008`.
- `connection_cancel_before_connect_request_never_sends_connect`: the mock
  report contains no `request connect`, proving the host-side wait path sends
  nothing to the sidecar.

## Out of scope

- Asynchronous connect (`SQL_ATTR_ASYNC_ENABLE` on is `HYC00`;
  `SQL_STILL_EXECUTING` is never returned).
- Cancelling a mid-session data operation through the DBC form beyond ADR
  0002's existing in-flight matching.
- A new wire message, a new export, or a `PROTOCOL_VERSION` bump.
- Automatic retry after `HY008`; the application retries (decision 7).
