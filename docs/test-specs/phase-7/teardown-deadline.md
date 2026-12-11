# Notification-only teardown deadlines (Phase 7, architecture finding F1)

Plan task: `arch-f1-teardown-deadline`, extended by
`7-disconnect-timeout-hyt01`. This slice gives notification-only
frees a fixed host teardown deadline. It has no SQL Server capture: it adds no
baseline scenario and changes no `test-data/expected/*`, `REQUIRED_SCENARIOS`,
or replay classification. It follows the frozen deadline table in
`docs/test-specs/phase-7/grpc-only-transport.md` §3.2 as narrowed by the
resolution section in `grpc-only-slice2-deadlines.md`. The follow-up slice
changes the `SQLDisconnect` expiry SQLSTATE to the reference's `HYT01` and
pins the reference's "the connection is still active" state.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldisconnect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreestmt-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetconnectattr-function?view=sql-server-ver17

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### `disconnect` — Returns

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_INVALID_HANDLE, or SQL_STILL_EXECUTING.

SQLSTATE rows that bear on expiry (the page lists the full table; these are
the applicable ones):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 08003 | Connection not open | (DM) The connection specified in the argument *ConnectionHandle* was not open. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request, and the connection is still active. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |

Argument rule:

> *ConnectionHandle* [Input] Connection handle.

Comments (state clearing):

> If an application calls **SQLDisconnect** before it has freed all statements associated with the connection, the driver, after it successfully disconnects from the data source, frees those statements and all descriptors that have been explicitly allocated on the connection.

### `free_stmt` — Returns

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

SQLSTATE rows:

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when **SQLFreeStmt** was called. … |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY092 | Option type out of range | (DM) The value specified for the argument *Option* was not: SQL_CLOSE SQL_DROP SQL_UNBIND SQL_RESET_PARAMS |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

Argument rule:

> SQL_DROP: This option is deprecated. A call to **SQLFreeStmt** with an *Option* of SQL_DROP is mapped in the Driver Manager to [SQLFreeHandle](sqlfreehandle-function).

### `set_connect_attr` — SQL_ATTR_CONNECTION_TIMEOUT

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_INVALID_HANDLE, or SQL_STILL_EXECUTING.

SQLSTATE rows that bear on expiry:

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |

Argument rule:

> If *Attribute* is an ODBC-defined attribute and *ValuePtr* is an integer, *StringLength* is ignored.

Attribute definition:

> SQL_ATTR_CONNECTION_TIMEOUT (ODBC 3.0) | An SQLUINTEGER value corresponding to the number of seconds to wait for any request on the connection to complete before returning to the application. The driver should return SQLSTATE HYT00 (Timeout expired) anytime that it is possible to time out in a situation not associated with query execution or login. If *ValuePtr* is equal to 0 (the default), there is no timeout.

Set before or after connection:

> SQL_ATTR_CONNECTION_TIMEOUT | Either

## Scenarios

One line per scenario; every scenario is a host test, not a `ScenarioDefinition`.

- `free_stmt_drop_notification_is_bounded_by_the_fixed_teardown_deadline` — mode `hang-free-stmt`, default `SQL_ATTR_CONNECTION_TIMEOUT` 0: `SQLFreeStmt(SQL_DROP)` returns `SQL_SUCCESS` under 1.5 s (the mock's hold is 2 s).
- `free_handle_stmt_notification_is_bounded_by_the_fixed_teardown_deadline` — mode `hang-free-stmt`: `SQLFreeHandle(SQL_HANDLE_STMT)` returns `SQL_SUCCESS` under 1.5 s.
- `free_connect_notification_is_bounded_by_the_fixed_teardown_deadline` — mode `hang-free-connect`, default connection timeout 0: `SQLFreeHandle(SQL_HANDLE_DBC)` returns `SQL_SUCCESS` under 1.5 s.
- `disconnect_keeps_the_connection_timeout_attribute` — mode `hang-disconnect`, `SQL_ATTR_CONNECTION_TIMEOUT` 1: `SQLDisconnect` returns `SQL_ERROR`/`HYT01` under 1.8 s; the connection stays active — `SQL_ATTR_CONNECTION_DEAD` reads `SQL_CD_FALSE`, a statement and an explicitly allocated descriptor from before the call stay valid handles (`SQLNumResultCols` is `SQL_ERROR`/`HY010`; `SQLGetDescField(SQL_DESC_COUNT)` succeeds), and a retried `SQLDisconnect` under a 10 s deadline succeeds; the default reads back 0.

## Expected outcomes

| Call | Return | SQLSTATE | Handle | Match |
| --- | --- | --- | --- | --- |
| `free_stmt(SQL_DROP)` with a hung `free_stmt` | `SQL_SUCCESS` under 1.5 s | none asserted | STMT | n/a |
| `free_handle(SQL_HANDLE_STMT)` with a hung `free_stmt` | `SQL_SUCCESS` under 1.5 s | none asserted | STMT | n/a |
| `free_handle(SQL_HANDLE_DBC)` with a hung `free_connect` | `SQL_SUCCESS` under 1.5 s | none asserted | DBC | n/a |
| `disconnect` under `SQL_ATTR_CONNECTION_TIMEOUT` 1 with a hung `disconnect` | `SQL_ERROR` under 1.8 s | `HYT01` | DBC | n/a |
| `get_connect_attr(SQL_ATTR_CONNECTION_DEAD)` after the expiry | `SQL_SUCCESS`, `SQL_CD_FALSE` | none | DBC | n/a |
| `num_result_cols` on the statement allocated before the expiry | `SQL_ERROR` | `HY010` (live handle on a connected DBC) | STMT | n/a |
| `get_desc_field(SQL_DESC_COUNT)` on the descriptor allocated before the expiry | `SQL_SUCCESS`, value 0 | none | DESC | n/a |
| retried `disconnect` with `SQL_ATTR_CONNECTION_TIMEOUT` 10 | `SQL_SUCCESS` under 10 s | none | DBC | n/a |
| `get_connect_attr(SQL_ATTR_CONNECTION_TIMEOUT)` with nothing set | `SQL_SUCCESS`, value 0 | none | DBC | n/a |

## Replay plan

- `DriverApi` methods needed: none. No `ScenarioDefinition` is added, so no
  P/Invoke wrapper or `ScenarioContext` change is needed.
- Replay test location and scenario filter: `test-harness/tests/teardown_deadline.rs`;
  no scenario filter. `REQUIRED_SCENARIOS`, the golden
  `replayable_scenarios_are_the_expected_set`, and the `PENDING_REPLAY` table
  are unchanged. The SQL Server baseline tool is not run.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Assertions: return codes, elapsed-time bounds, `SQLGetConnectAttr` read-back
  (`SQL_ATTR_CONNECTION_TIMEOUT`, `SQL_ATTR_CONNECTION_DEAD`),
  `SQLNumResultCols` on the preserved statement, `SQLGetDescField` on the
  preserved descriptor, and `SQLGetDiagRec` SQLSTATE on the DBC and statement.
  `step_matches` is not used.
- Outcome for every scenario: no scenario is a baseline case. Every scenario is
  a host test whose replay class is `replay: n/a`, `portability: n/a`. The
  fixed-deadline cases are red before the coder implements the slice and green
  after. `disconnect_keeps_the_connection_timeout_attribute` is red before this
  slice (`08S01`, DBC marked dead, statement and descriptor freed) and green
  after (`HYT01`, connection still active).

## Conflicts / pending

- `SQLDisconnect` expiry, settled interpretation: the reference lists `HYT01`
  ("…and the connection is still active") for a connection-timeout expiry, and
  frees a connection's statements and explicitly allocated descriptors only
  *after it successfully disconnects*. On an `SQL_ATTR_CONNECTION_TIMEOUT`
  expiry of `SQLDisconnect` the host therefore posts `HYT01`, keeps the DBC
  connected, and preserves the connection's statements and explicitly allocated
  descriptors so the application can retry `SQLDisconnect`. Only a successful
  disconnect, a sidecar-reported `08003`, or a non-timeout transport failure
  (`08S01`, or `HY000` for a server-reported failure) clears host state; only
  the connection-timeout expiry preserves it.
- The mock fixes `MOCK_SIDECAR_MODE` for the sidecar process and the fixture
  forwarder spawns one child per channel, so clearing the process variable
  cannot change the live session. The retry observable therefore raises
  `SQL_ATTR_CONNECTION_TIMEOUT` above the mock's 2 s bounded hold instead of
  clearing the mode; success still proves the session stayed usable and the DBC
  connected.
- `SQLFreeStmt` and `SQLSetConnectAttr` both list a `HYT01` row, but the frees
  are notifications whose reply and diagnostics the application never observes.
  The fixed 1 s teardown deadline is a host decision; a user-set
  `SQL_ATTR_CONNECTION_TIMEOUT` of 0 must not make those notifications
  unbounded. `SQLFreeHandle(SQL_HANDLE_ENV)` keeps the existing 30 s env
  handshake bound.
