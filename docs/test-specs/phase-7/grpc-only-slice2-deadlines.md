# Attribute-derived request deadlines (Phase 7, slice 2)

Plan task: `7-grpc-only-slice2-deadlines`. This slice retires `IpcTimeoutMs`
and derives every request deadline from the ODBC attribute the frozen table in
`docs/test-specs/phase-7/grpc-only-transport.md` §3.2 names. It has no SQL
Server capture: it adds no baseline scenario and changes no
`test-data/expected/*`, `REQUIRED_SCENARIOS`, or replay classification.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetconnectattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqltables-function?view=sql-server-ver17

## Reference digest

Verbatim from the pages above, with the Markdown escape backslashes removed. Do
not paraphrase. Rows the slice does not touch are omitted from the long tables.

### `set_stmt_attr` — SQL_ATTR_QUERY_TIMEOUT

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

SQLSTATE rows:

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01S02 | Option value changed | The driver did not support the value specified in *ValuePtr*, or the value specified in *ValuePtr* was invalid because of implementation working conditions, so the driver substituted a similar value. (**SQLGetStmtAttr** can be called to determine the temporarily substituted value.) The substitute value is valid for the *StatementHandle* until the cursor is closed, at which point the statement attribute reverts to its previous value. The statement attributes that can be changed are: SQL_ATTR_CONCURRENCY SQL_ATTR_CURSOR_TYPE SQL_ATTR_KEYSET_SIZE SQL_ATTR_MAX_LENGTH SQL_ATTR_MAX_ROWS SQL_ATTR_QUERY_TIMEOUT SQL_ATTR_ROW_ARRAY_SIZE SQL_ATTR_SIMULATE_CURSOR (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY024 | Invalid attribute value | Given the specified *Attribute* value, an invalid value was specified in *ValuePtr*. (The Driver Manager returns this SQLSTATE only for connection and statement attributes that accept a discrete set of values, such as SQL_ATTR_ACCESS_MODE or SQL_ATTR_ASYNC_ENABLE. For all other connection and statement attributes, the driver must verify the value specified in *ValuePtr*.) The *Attribute* argument was SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC, and *ValuePtr* was an explicitly allocated descriptor handle that is not on the same connection as the *StatementHandle* argument. |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC statement attribute for the version of ODBC supported by the driver but was not supported by the driver. The *Attribute* argument was SQL_ATTR_ASYNC_ENABLE, and a call to **SQLGetInfo** with an *InfoType* of SQL_ASYNC_MODE returns SQL_AM_CONNECTION. The *Attribute* argument was SQL_ATTR_ENABLE_AUTO_IPD, and the value of the connection attribute SQL_ATTR_AUTO_IPD was SQL_FALSE. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |

Argument rule:

> *ValuePtr* [Input] Value to be associated with *Attribute*. Depending on the value of *Attribute*, *ValuePtr* will be one of the following: … A SQLULEN value. …

> *StringLength* [Input] If *Attribute* is an ODBC-defined attribute and *ValuePtr* points to a character string or a binary buffer, this argument should be the length of **ValuePtr*. If *Attribute* is an ODBC-defined attribute and *ValuePtr* is an integer, *StringLength* is ignored.

Attribute definition:

> SQL_ATTR_QUERY_TIMEOUT (ODBC 1.0) | An SQLULEN value corresponding to the number of seconds to wait for a SQL statement to execute before returning to the application. If *ValuePtr* is equal to 0 (default), there is no timeout. If the specified timeout exceeds the maximum timeout in the data source or is smaller than the minimum timeout, **SQLSetStmtAttr** substitutes that value and returns SQLSTATE 01S02 (Option value changed). Note that the application need not call **SQLCloseCursor** to reuse the statement if a **SELECT** statement timed out. The query timeout set in this statement attribute is valid in both synchronous and asynchronous modes.

### `set_connect_attr` — SQL_ATTR_LOGIN_TIMEOUT and SQL_ATTR_CONNECTION_TIMEOUT

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_INVALID_HANDLE, or SQL_STILL_EXECUTING.

SQLSTATE rows:

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01S02 | Option value changed | The driver did not support the value specified in *ValuePtr* and substituted a similar value. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC connection or statement attribute for the version of ODBC supported by the driver but was not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |

Argument rule:

> If *Attribute* is an ODBC-defined attribute and *ValuePtr* is an integer, *StringLength* is ignored.

Set before or after connection:

> SQL_ATTR_CONNECTION_TIMEOUT | Either

> SQL_ATTR_LOGIN_TIMEOUT | Before

Attribute definitions:

> SQL_ATTR_CONNECTION_TIMEOUT (ODBC 3.0) | An SQLUINTEGER value corresponding to the number of seconds to wait for any request on the connection to complete before returning to the application. The driver should return SQLSTATE HYT00 (Timeout expired) anytime that it is possible to time out in a situation not associated with query execution or login. If *ValuePtr* is equal to 0 (the default), there is no timeout.

> SQL_ATTR_LOGIN_TIMEOUT (ODBC 1.0) | An SQLUINTEGER value corresponding to the number of seconds to wait for a login request to complete before returning to the application. The default is driver-dependent. If *ValuePtr* is 0, the timeout is disabled and a connection attempt will wait indefinitely. If the specified timeout exceeds the maximum login timeout in the data source, the driver substitutes that value and returns SQLSTATE 01S02 (Option value changed).

### `exec_direct` — timeout SQLSTATE rows

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NEED_DATA, SQL_STILL_EXECUTING, SQL_ERROR, SQL_NO_DATA, SQL_INVALID_HANDLE, or SQL_PARAM_DATA_AVAILABLE.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL_ATTR_QUERY_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |

### `driver_connect` — timeout SQLSTATE rows

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_ERROR, SQL_INVALID_HANDLE, or SQL_STILL_EXECUTING.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| HYT00 | Timeout expired | The login timeout period expired before the connection to the data source completed. The timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_LOGIN_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |

Connection attribute:

> The SQL_ATTR_LOGIN_TIMEOUT connection attribute, set using **SQLSetConnectAttr**, defines the number of seconds to wait for a login request to complete with a successful connection by the driver before returning to the application. If the user is prompted to complete the connection string, a waiting period for each login request begins when the driver starts the connection process.

### `get_info` — SQLSTATE table

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

Diagnostics are obtained with a *HandleType* of SQL_HANDLE_DBC.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | The buffer **InfoValuePtr* was not large enough to return all the requested information. Therefore, the information was truncated. The length of the requested information in its untruncated form is returned in **StringLengthPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08003 | Connection not open | (DM) The type of information requested in *InfoType* requires an open connection. Of the information types reserved by ODBC, only SQL_ODBC_VER can be returned without an open connection. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the **MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY024 | Invalid attribute value | (DM) The *InfoType* argument was SQL_DRIVER_HSTMT, and the value pointed to by *InfoValuePtr* was not a valid statement handle. (DM) The *InfoType* argument was SQL_DRIVER_HDESC, and the value pointed to by *InfoValuePtr* was not a valid descriptor handle. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. (DM) The value specified for *BufferLength* was an odd number, and **InfoValuePtr* was of a Unicode data type. |
| HY096 | Information type out of range | The value specified for the argument *InfoType* was not valid for the version of ODBC supported by the driver. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional field not implemented | The value specified for the argument *InfoType* was a driver-specific value that is not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver that corresponds to the *ConnectionHandle* does not support the function. |

The page has no HYT00 row. HYT01 is its only timeout SQLSTATE.

### `tables` — SQLSTATE table

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.

Diagnostics are obtained with a *HandleType* of SQL_HANDLE_STMT.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL_NO_DATA and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL_NO_DATA. A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back because of a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the **MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, the *CatalogName* argument was a null pointer, and the SQL_CATALOG_NAME *InfoType* returns that catalog names are supported. (DM) The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, and the *SchemaName* or *TableName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when SQLTables was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the length arguments was less than 0 but not equal to SQL_NTS. The value of one of the name length arguments exceeded the maximum length value for the corresponding name. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A catalog was specified, and the driver or data source does not support catalogs. A schema was specified, and the driver or data source does not support schemas. A string search pattern was specified for the catalog name, table schema, or table name, and the data source does not support search patterns for one or more of those arguments. The combination of the current settings of the SQL_ATTR_CONCURRENCY and SQL_ATTR_CURSOR_TYPE statement attributes was not supported by the driver or data source. The SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_VARIABLE, and the SQL_ATTR_CURSOR_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the requested result set. The timeout period is set through **SQLSetStmtAttr**, SQL_ATTR_QUERY_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

## Frozen deadline table (§3.2) with governing evidence

The table, the SQLSTATE assignments, and the `0`-means-no-deadline rule are
frozen by `docs/test-specs/phase-7/grpc-only-transport.md` §3.2 and ADR 0007
decisions 6-7. This section restates them; it does not edit them.

| Operation | Deadline source | Expiry SQLSTATE | Governing reference evidence |
| --- | --- | --- | --- |
| `hello` + `alloc_env` at `SQLAllocHandle(ENV)` | No DBC exists, so no attribute applies: a fixed host constant, 30 s | `08001` recorded on the host-only environment | The reference defines no timeout attribute before a DBC exists; the value is host-defined. ADR 0008 §5 establish-time rule; 30 s matches the retired default. |
| `SQLConnect` / `SQLDriverConnect` (connect and auth exchange) | DBC `SQL_ATTR_LOGIN_TIMEOUT` | `HYT00` on the DBC | `driver_connect` HYT00: "The login timeout period expired before the connection to the data source completed. The timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_LOGIN_TIMEOUT." |
| `SQLPrepare`, `SQLExecDirect`, `SQLExecute`, `SQLFetch`, `SQLFetchScroll`, `SQLExtendedFetch` | statement `SQL_ATTR_QUERY_TIMEOUT` | `HYT00` on the statement | `exec_direct` HYT00: "The query timeout period expired before the data source returned the result set." `tables` HYT00 is the same query-timeout path. |
| Catalog and info requests (`SQLTables`, `SQLColumns`, `SQLPrimaryKeys`, `SQLStatistics`, `SQLSpecialColumns`, `SQLForeignKeys`, `SQLProcedures`, `SQLProcedureColumns`, `SQLTablePrivileges`, `SQLColumnPrivileges`, `SQLGetInfo`, `SQLDescribeParam`) | DBC `SQL_ATTR_CONNECTION_TIMEOUT` | `HYT01` on the calling handle | `get_info` lists HYT01 and no HYT00. `tables` lists HYT01 as the connection-timeout expiry. `set_connect_attr` defines the attribute as "the number of seconds to wait for any request on the connection to complete … not associated with query execution or login". |
| Best-effort teardown (`disconnect`, `free_connect`, `free_stmt`, `free_env`) | The DBC's `SQL_ATTR_CONNECTION_TIMEOUT`; the env default for `free_env` | Ignored, as today | The reference defines no teardown deadline; the transport fate is a driver decision (ADR 0007 decision 3). The notification-only frees are narrowed by `## Resolution: notification-only frees take a fixed teardown bound`; that resolution governs. |
| Cancel acknowledgement | The deadline of the operation it targets | `08001` for a missed acknowledgement, as today | The reference defines no cancel deadline; ADR 0002 decision 4 and the existing behavior govern. |

Consequences that the tests must hold:

- A `0` attribute waits without a deadline. `SQL_ATTR_LOGIN_TIMEOUT` 0 "will
  wait indefinitely"; `SQL_ATTR_QUERY_TIMEOUT` 0 means "there is no timeout";
  `SQL_ATTR_CONNECTION_TIMEOUT` 0 means "there is no timeout". The host does not
  substitute a private default for 0.
- `SQL_ATTR_QUERY_TIMEOUT` accepts every nonnegative value and reads it back.
  The driver has no data-source minimum or maximum, so no `01S02` substitution
  is defined for this attribute.
- A missed attribute deadline cancels the in-flight RPC and loses the request,
  not the session. `08001` and `08S01` stay reserved for a closed channel,
  failed authentication, an unsupported protocol version, or a malformed reply.
- Pipe expiry keeps its kill-and-reap session fate in this slice; gRPC expiry
  cancels the RPC and keeps the session.

## Expected outcomes

| Call | Return | SQLSTATE | Handle | Match |
| --- | --- | --- | --- | --- |
| Attribute value 0 for any of the three timeouts | Operation runs to completion (or to its own server outcome) | none from a deadline | as today | n/a |
| `set_stmt_attr(QUERY_TIMEOUT, n)` / `get_stmt_attr(QUERY_TIMEOUT)` | `SQL_SUCCESS` / `SQL_SUCCESS` with `n` | none; no `01S02` | STMT | n/a |
| statement operation expires under `QUERY_TIMEOUT` | `SQL_ERROR` | `HYT00` | STMT | n/a |
| connect/auth expires under `LOGIN_TIMEOUT` | `SQL_ERROR` | `HYT00` | DBC | n/a |
| catalog (`tables` family) expires under `CONNECTION_TIMEOUT` | `SQL_ERROR` | `HYT01` | STMT | n/a |
| `get_info` expires under `CONNECTION_TIMEOUT` | `SQL_ERROR` | `HYT01` | DBC | n/a |
| `hello`/`alloc_env` exceeds 30 s | `SQLAllocHandle(ENV)` returns `SQL_SUCCESS` with a host-only environment; the connect entrypoint returns `SQL_ERROR` | `08001` stored for the connect | ENV then DBC | n/a |
| cancel acknowledgement misses its target's deadline | `SQL_ERROR` | `08001` | STMT/DBC | n/a |
| channel closed, auth failed, unsupported protocol version, malformed reply | `SQL_ERROR` | `08S01` (or the existing specific state) | as today | n/a |
| stale `IpcTimeoutMs` registry value with an otherwise valid key | load succeeds; value is ignored | none | n/a | n/a |

## Acceptance cases and per-row test matrix

Every row below is a host test, not a `ScenarioDefinition`; the replay class is
`replay: n/a`, `portability: n/a` for all of them (see the replay plan).

| Case | Tier | Existing file / test to extend | Fixture or helper change | Expected outcome |
| --- | --- | --- | --- | --- |
| `deadline_zero_waits` | unit | `sdk/src/session.rs` tests module: extend `wait_for` coverage with the `None` branch; `sdk/src/sidecar.rs` `request` tests | `Sidecar::request`/`Session::wait` take an `Option<Duration>` per request; a test reply delayed past the old default still succeeds | no deadline; the request completes |
| `query_timeout_roundtrip` | unit + ABI | `sdk/src/odbc/attributes.rs` tests module: add `statement_query_timeout_round_trips` beside `statement_max_rows_is_stored_and_negative_is_rejected` (no existing unit test covers the attribute); `sdk/abi-tests/tests/statement.rs` `attributes_through_the_dll` and `wide_attributes_through_the_dll` (the latter currently asserts `SQL_ERROR`/`HYC00` for `SQL_ATTR_QUERY_TIMEOUT` 5 at the wide-attribute step) | store the value instead of the fixed 0 at `SQL_ATTR_QUERY_TIMEOUT`; the ABI read-back path already exists | set 0 and a positive value both `SQL_SUCCESS`, read back exactly, no `01S02` |
| `query_timeout_expiry` | SDK harness | `test-harness/tests/ipc_deadline.rs`: add a test beside `hung_sidecar_times_out_and_later_calls_fail_fast` | `test-harness/src/bin/mock_sidecar.rs`: add a targeted post-connect `hang` mode (for example `hang-exec-direct`) that serves the handshake, `alloc_env`, `alloc_connect`, and `connect`, then withholds only the named request; reuse `slow` for the in-time case | `exec_direct` returns `SQL_ERROR`/`HYT00` on the statement within the set seconds; pipe kills and reaps the mock |
| `query_timeout_expiry_abi` | ABI | `sdk/abi-tests/tests/timeouts.rs`: new test (the cancel precedent is `auth_abi.rs::cancel_handle_interrupts_a_hung_connect_through_the_dll`); `DriverConfigFixture` stops writing `IpcTimeoutMs` | same targeted mock hang mode; set `SQL_ATTR_QUERY_TIMEOUT` through the DLL | `SQLExecDirect` is `SQL_ERROR`/`HYT00`, diagnostic on `SQL_HANDLE_STMT` |
| `login_timeout_expiry` | SDK harness | `test-harness/tests/ipc_deadline.rs`: new test using the mock `hang` mode (it serves the handshake and `alloc_env`, then withholds `connect`) | no new mode; drop `SidecarConfig::new_with_timeout` from the fixture | `driver_connect` returns `SQL_ERROR`/`HYT00` on the DBC; pipe reaps the mock |
| `login_timeout_expiry_abi` | ABI | `sdk/abi-tests/tests/timeouts.rs`: new test using the mock `hang` mode | `DriverConfigFixture::with_sidecar(mock)`; set `SQL_ATTR_LOGIN_TIMEOUT` 1 before `SQLDriverConnect` | `SQLDriverConnect` is `SQL_ERROR`/`HYT00`, diagnostic on `SQL_HANDLE_DBC` |
| `connection_timeout_catalog` | SDK harness | `test-harness/tests/ipc_deadline.rs`: new test; `mock sidecar` targeted post-connect hang for `get_tables` | set `SQL_ATTR_CONNECTION_TIMEOUT` 1 on the DBC; no query timeout | `SQLTables` is `SQL_ERROR`/`HYT01`, diagnostic on `SQL_HANDLE_STMT`; setting a query timeout does not change the source |
| `connection_timeout_info` | SDK harness + ABI | `test-harness/tests/ipc_deadline.rs` new test; `sdk/abi-tests/tests/connect.rs` `get_info_through_the_dll` adds a `SQL_DBMS_NAME` timeout case | targeted post-connect hang for `get_info` | `SQLGetInfo` is `SQL_ERROR`/`HYT01`, diagnostic on `SQL_HANDLE_DBC` |
| `env_handshake_deadline` | unit | `sdk/src/odbc/ffi/env.rs` tests module: extend `rejected_first_call_leaves_a_host_only_env_with_08001`; add a constant assertion | name a fixed 30 s host constant (for example `ENV_HANDSHAKE_TIMEOUT`), shared by `run_handshake`'s `hello` and `alloc_env`; add a test-only duration seam so the test does not sleep 30 s | the constant is 30 s; a hung handshake leaves a host-only environment and the connect entrypoint reports `08001` |
| `cancel_ack_deadline` | unit + ABI | `sdk/src/sidecar.rs` `a_cancel_ack_deadline_aborts_through_the_seam` and `grpc_cancel_ack_timeout_keeps_the_session_alive`; `sdk/src/session.rs` `a_cancel_ack_timeout_is_a_transport_failure`; `sdk/abi-tests/tests/auth_abi.rs` `cancel_handle_interrupts_a_hung_connect_through_the_dll` | `Sidecar::cancel`/`send_cancel` receive the targeted operation's deadline instead of the environment default; pass the in-flight record's deadline | a cancel of a connect waits under `LOGIN_TIMEOUT` (not `CONNECTION_TIMEOUT`); a missed ack is `08001` |
| `pipe_fate` | unit + SDK harness | `sdk/src/sidecar.rs` `pipe_request_deadline_still_kills_the_session`; `test-harness/tests/ipc_deadline.rs` `hung_sidecar_times_out_and_later_calls_fail_fast` and `freeing_the_environment_reaps_a_wrapper_tree` | per-request deadline argument | expiry kills and reaps the session; later calls fail without blocking |
| `grpc_fate` | unit + SDK harness | `sdk/src/sidecar.rs` `grpc_request_deadline_cancels_the_rpc_and_keeps_the_session_alive` and `grpc_cancel_ack_timeout_keeps_the_session_alive`; `sdk/src/odbc/ffi/env.rs` `established_timeout_keeps_the_session_alive` | per-request deadline argument | expiry cancels the RPC and keeps the session; the channel stays usable |
| `ipc_timeout_retired` | unit + harness | `sdk/src/config.rs` tests: replace `registry_ipc_timeout_is_used`, `registry_ipc_timeout_zero_disables`, `registry_ipc_timeout_invalid_is_im001`; keep `registry_ipc_timeout_alone_is_not_found_im002` and `registry_setup_and_timeout_only_key_is_not_found_im002` as not-found coverage; update `registry_pipe_minimal_loads`; `test-harness/src/lib.rs` context helpers; call sites in `ipc_deadline.rs`, `timeouts.rs`, `auth_abi.rs`; `sdk/src/setup/engine.rs` test fixture | delete `REGISTRY_IPC_TIMEOUT_MS`, `DEFAULT_IPC_TIMEOUT_MS`, `ipc_timeout_ms`, `ipc_timeout()`, and the `SidecarConfig` `*_with_timeout` constructors | a stale `IpcTimeoutMs` is an ignored unknown registry value; no request takes its deadline from the registry |
| `cross_implementation_unchanged` | cross-implementation | `test-harness` `--replay` and `--queries` golden tiers, `scripts/test.ps1`; the samples' pipe transport (the `--grpc` tiers become the default in slice 3) | no sample or harness registry fixture writes `IpcTimeoutMs`; every request carries an `Option<Duration>` per call | the existing golden replay and query tiers stay green with zero attributes set, on both transports as each tier lands |
| `no_baseline_change` | repository | `test-harness/src/function_baselines.rs` `REQUIRED_SCENARIOS`; `test-harness/src/function_baseline_replay.rs` golden list and `PENDING_REPLAY`; `tools/sqlserver-baseline/`; `test-data/expected/*` | none | no scenario, baseline JSON, CSV, or replay list changes; `git diff --stat test-data` is empty |

## Call-site coverage

The matrix exercises one representative per deadline source; the coder must
thread the same deadline through every call site the frozen table names:

- statement `SQL_ATTR_QUERY_TIMEOUT`: `prepare`, `exec_direct`, `execute`,
  `fetch`, `fetch_scroll`, and `extended_fetch` in
  `sdk/src/odbc/ffi/statement.rs`.
- DBC `SQL_ATTR_CONNECTION_TIMEOUT`: `columns`, `primary_keys`, `statistics`,
  `special_columns`, `foreign_keys`, `procedures`, `procedure_columns`,
  `table_privileges`, `column_privileges`, and `describe_param` in
  `sdk/src/odbc/ffi/statement.rs`, plus `get_info` in `sdk/src/odbc/info.rs`.
- DBC `SQL_ATTR_LOGIN_TIMEOUT`: the `connect` request in
  `sdk/src/odbc/ffi/connection.rs`, including the auth exchange the request
  carries.
- A fixed 1 s teardown deadline for notification-only frees: `free_stmt`
  (`SQLFreeStmt(SQL_DROP)` and `SQLFreeHandle(SQL_HANDLE_STMT)`) and the
  `disconnect`/`free_connect` pair sent by `release_connection`, with the reply
  ignored. `SQLDisconnect` keeps the DBC `SQL_ATTR_CONNECTION_TIMEOUT`;
  `SQLFreeHandle(SQL_HANDLE_ENV)` keeps the 30 s env handshake bound.

The deadline is one `Option<Duration>` per request (`None` for `0`); the host
does not read a registry value for it.

## Replay plan

- `DriverApi` methods needed: none. This slice adds no SQL Server baseline
  scenario, so no P/Invoke wrapper or `ScenarioContext` change is needed.
- Replay test location and scenario filter: not applicable. No
  `ScenarioDefinition` is added; `REQUIRED_SCENARIOS`, the golden
  `replayable_scenarios_are_the_expected_set`, and the `PENDING_REPLAY` table
  are unchanged. The SQL Server baseline tool is not run.
- `PENDING_REPLAY` entries this spec adds or removes: none. There is no
  new flex/portable scenario, so the "replayed green or pending with a reason"
  rule is satisfied vacuously.
- Assertions: `step_matches` is not used. The tests assert return codes,
  SQLSTATEs and their handle type, elapsed-time bounds, process exit/pid
  liveness, registry-load behavior, and `SQLGetStmtAttr`/`SQLGetConnectAttr`
  read-back.
- Outcome for every case: red before the coder implements the slice, green
  after, in the unit, SDK-harness, and ABI tiers. No case is classified
  `replay: flex` or `portability: portable`; every case is a host test, so its
  replay class is `n/a`.

## Resolution: `HYT01` stands for catalog/info expiry

The open deferred item, "Catalog/info deadline SQLSTATE: `HYT01` vs
`SQLSetConnectAttr`'s `HYT00`", is resolved in favor of `HYT01`.

- `SQLGetInfo`'s SQLSTATE table lists `HYT01` — "The connection timeout period
  expired before the data source responded to the request. The connection
  timeout period is set through **SQLSetConnectAttr**,
  SQL_ATTR_CONNECTION_TIMEOUT." It has no `HYT00` row.
- `SQLTables`'s SQLSTATE table lists `HYT01` with the same connection-timeout
  wording, and lists `HYT00` only for the query-timeout path
  (`SQL_ATTR_QUERY_TIMEOUT`). The catalog/info row of the frozen table selects
  `SQL_ATTR_CONNECTION_TIMEOUT` as the deadline source, so `HYT01` is the row
  that matches the source.
- The `SQLSetConnectAttr` description of `SQL_ATTR_CONNECTION_TIMEOUT` says the
  driver "should return SQLSTATE HYT00 (Timeout expired) anytime that it is
  possible to time out in a situation not associated with query execution or
  login". That attribute-level sentence conflicts with the function-level
  tables for catalog/info calls. The function-level tables are specific to the
  calls, and both name `HYT01` for the connection-timeout source, so `HYT01`
  stands. The `HYT00` sentence is recorded as the documented reference
  deviation: the driver follows the operation tables, not the attribute
  description's general sentence, for `SQLTables`-family and `SQLGetInfo`
  expiry.

The frozen §3.2 table and ADR 0007 decisions 6-7 are not edited; this section
adds the omitted `HYT00` sentence and the `SQLGetInfo`/`SQLTables` evidence that
the deferred item asked for. `docs/archive/deferred.md` records the resolution.

## Resolution: notification-only frees take a fixed teardown bound

Architecture finding F1 (`docs/audits/architecture/agreed-findings.md`) resolves the
best-effort teardown row without editing the frozen §3.2 table or ADR 0007
decision 7. Two rules separate notification-only frees from user operations:

- **Notification-only frees take a fixed host teardown deadline of 1 s.** This
  covers `free_stmt` (sent by both `SQLFreeStmt(SQL_DROP)` and
  `SQLFreeHandle(SQL_HANDLE_STMT)`) and the `disconnect`/`free_connect` pair
  `release_connection` sends for `SQLFreeHandle(SQL_HANDLE_DBC)`. Their replies
  are discarded and the application-visible return code does not change, so a
  user-set `SQL_ATTR_CONNECTION_TIMEOUT` of 0 must not make them unbounded.
  The reviewable fixture is `docs/test-specs/phase-7/teardown-deadline.md` and
  `test-harness/tests/teardown_deadline.rs`, which assert completion well
  inside the mock's 2 s bounded hold.
- **`SQLDisconnect` keeps the DBC `SQL_ATTR_CONNECTION_TIMEOUT`.** It is a user
  operation whose return code and diagnostics are observed, and 0 still means
  no deadline (it may block). `SQLFreeHandle(SQL_HANDLE_ENV)` keeps the
  existing 30 s env handshake bound.

The reference evidence for the keeping rule is the `SQLDisconnect` page's
expiry row:

> HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request, and the connection is still active. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT.

`SQLFreeStmt` and `SQLSetConnectAttr` each list `HYT01` too, but the frees are
notifications whose reply and diagnostics the application never observes; the
fixed 1 s bound is a host decision, not a reference-imposed value.

The host's existing `SQLDisconnect` mapping posts `08S01`, not the reference's
`HYT01`, for this expiry. That deviation predates this task and is recorded by
the architect in `docs/archive/deferred.md`; the teardown fixture pins the current
`08S01` so a change stays deliberate.

## Conflicts / pending

- no blocking conflict. The only reference tension is the `SQLSetConnectAttr`
  `HYT00` sentence resolved above; `HYT01` is defensible from the two
  function-level tables and stands.
- Implementation dependencies the coder must supply before these tests can go
  green: the per-request deadline argument on `Sidecar::request`/`Session::wait`;
  a targeted post-connect mock hang mode; a test seam for the fixed 30 s
  handshake constant; and removal of the `IpcTimeoutMs` config surface and its
  `SidecarConfig` timeout constructors.
- No capture or baseline change is needed or permitted for this slice.
