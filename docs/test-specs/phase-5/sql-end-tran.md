# SQLEndTran (Phase 5)

## Reference

- [SQLEndTran function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlendtran-function?view=sql-server-ver17)
  (fetched 2026-12-07)
- [SQLSetConnectAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetconnectattr-function?view=sql-server-ver17)
  (`SQL_ATTR_AUTOCOMMIT`; the host accepts only `SQL_AUTOCOMMIT_ON`)
- [SQLGetFunctions function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetfunctions-function?view=sql-server-ver17)
- Windows SDK `um/sql.h` / `um/sqlext.h`: `SQL_HANDLE_ENV` 1,
  `SQL_HANDLE_DBC` 2, `SQL_HANDLE_STMT` 3, `SQL_HANDLE_DESC` 4, `SQL_COMMIT` 0,
  `SQL_ROLLBACK` 1, `SQL_API_SQLENDTRAN` 1005, `SQL_API_SQLTRANSACT` 23.

## Reference digest

Verbatim from the SQLEndTran page above. Do not paraphrase.

### Summary

**SQLEndTran** requests a commit or rollback operation for all active
operations on all statements associated with a connection. **SQLEndTran** can
also request that a commit or rollback operation be performed for all
connections associated with an environment.

Note

For more information about what the Driver Manager maps this function to when
an ODBC 3.*x* application is working with an ODBC 2.*x* driver, see [Mapping
Replacement Functions for Backward Compatibility of
Applications](../develop-app/mapping-replacement-functions-for-backward-compatibility-of-applications).

**Conformance** Version Introduced: ODBC 3.0 Standards Compliance: ISO 92

### Syntax

```cpp
SQLRETURN SQLEndTran(  
     SQLSMALLINT   HandleType,  
     SQLHANDLE     Handle,  
     SQLSMALLINT   CompletionType);  
```

### Arguments

*HandleType* [Input] Handle type identifier. Contains either SQL\_HANDLE\_ENV
(if *Handle* is an environment handle) or SQL\_HANDLE\_DBC (if *Handle* is a
connection handle).

*Handle* [Input] The handle, of the type indicated by *HandleType*, indicating
the scope of the transaction. See "Comments" for more information.

*CompletionType* [Input] One of the following two values:

SQL\_COMMIT SQL\_ROLLBACK

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, SQL\_INVALID\_HANDLE, or
SQL\_STILL\_EXECUTING.

### Diagnostics

When **SQLEndTran** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with the
appropriate *HandleType* and *Handle*. The following table lists the SQLSTATE
values commonly returned by **SQLEndTran** and explains each one in the
context of this function; the notation "(DM)" precedes the descriptions of
SQLSTATEs returned by the Driver Manager. The return code associated with each
SQLSTATE value is SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08003 | Connection not open | (DM) The *HandleType* was SQL\_HANDLE\_DBC, and the *Handle* was not in a connected state. |
| 08007 | Connection failure during transaction | The *HandleType* was SQL\_HANDLE\_DBC, and the connection associated with the *Handle* failed during the execution of the function, and it cannot be determined whether the requested **COMMIT** or **ROLLBACK** occurred before the failure. |
| 25S01 | Transaction state unknown | One or more of the connections in *Handle* failed to complete the transaction with the outcome specified, and the outcome is unknown. |
| 25S02 | Transaction is still active | The driver was not able to guarantee that all work in the global transaction could be completed atomically, and the transaction is still active. |
| 25S03 | Transaction is rolled back | The driver was not able to guarantee that all work in the global transaction could be completed atomically, and all work in the transaction active in *Handle* was rolled back. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40002 | Integrity constraint violation | The *CompletionType* was SQL\_COMMIT, and the commitment of changes caused integrity constraint violation. As a result, the transaction was rolled back. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*szMessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *ConnectionHandle*. The function was called, and before it finished executing [SQLCancelHandle Function](sqlcancelhandle-function) was called on the *ConnectionHandle*. Then the function was called again on the *ConnectionHandle*. The function was called, and before it finished executing **SQLCancelHandle** was called on the *ConnectionHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for a statement handle associated with the *ConnectionHandle* and was still executing when **SQLEndTran** was called. (DM) An asynchronously executing function (not this one) was called for the *ConnectionHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for a statement handle associated with the *ConnectionHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) An asynchronously executing function (not this one) was called for the *Handle* with *HandleType* set to SQL\_HANDLE\_DBC and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for one of the statement handles associated with *Handle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. |
| HY012 | Invalid transaction operation code | (DM) The value specified for the argument *CompletionType* was neither SQL\_COMMIT nor SQL\_ROLLBACK. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY092 | Invalid attribute/option identifier | (DM) The value specified for the argument *HandleType* was neither SQL\_HANDLE\_ENV nor SQL\_HANDLE\_DBC. |
| HY115 | SQLEndTran is not allowed for an environment that contains a connection with asynchronous function execution enabled | (DM) *HandleType* cannot be set to SQL\_HANDLE\_ENV if asynchronous execution of connection functions is enabled for a connection in the environment. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, refer to the Comments section of this topic. |
| HYC00 | Optional feature not implemented | The driver or data source does not support the **ROLLBACK** operation. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *ConnectionHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Comments

For an ODBC 3.*x* driver, if *HandleType* is SQL\_HANDLE\_ENV and *Handle* is a
valid environment handle, then the Driver Manager will call **SQLEndTran** in
each driver associated with the environment. The *Handle* argument for the call
to a driver will be the driver's environment handle. For an ODBC 2.*x* driver,
if *HandleType* is SQL\_HANDLE\_ENV and *Handle* is a valid environment handle,
and there are multiple connections in a connected state in that environment,
then the Driver Manager will call **SQLTransact** in the driver once for each
connection in a connected state in that environment. The *Handle* argument in
each call will be the connection's handle. In either case, the driver will
attempt to commit or roll back transactions, depending on the value of
*CompletionType*, on all connections that are in a connected state on that
environment. Connections that are not active do not affect the transaction.

Note

**SQLEndTran** cannot be used to commit or roll back transactions on a shared
environment. SQLSTATE HY092 (Invalid attribute/option identifier) will be
returned if **SQLEndTran** is called with *Handle* set to either the handle of a
shared environment or the handle of a connection on a shared environment.

The Driver Manager will return SQL\_SUCCESS only if it receives SQL\_SUCCESS
for each connection. If the Driver Manager receives SQL\_ERROR on one or more
connections, it returns SQL\_ERROR to the application, and the diagnostic
information is placed in the diagnostic data structure of the environment. To
determine which connection or connections failed during the commit or rollback
operation, the application can call **SQLGetDiagRec** for each connection.

Note

The Driver Manager does not simulate a global transaction across all
connections and therefore does not use two-phase commit protocols.

If *CompletionType* is SQL\_COMMIT, **SQLEndTran** issues a commit request for
all active operations on any statement associated with an affected connection.
If *CompletionType* is SQL\_ROLLBACK, **SQLEndTran** issues a rollback request
for all active operations on any statement associated with an affected
connection. If no transactions are active, **SQLEndTran** returns SQL\_SUCCESS
with no effect on any data sources. For more information, see [Committing and
Rolling Back Transactions](../develop-app/committing-and-rolling-back-transactions).

If the driver is in manual-commit mode (by calling **SQLSetConnectAttr** with
the SQL\_ATTR\_AUTOCOMMIT attribute set to SQL\_AUTOCOMMIT\_OFF), a new
transaction is implicitly started when a SQL statement that can be contained
within a transaction is executed against the current data source. For more
information, see [Commit Mode](../develop-app/commit-mode).

To determine how transaction operations affect cursors, an application calls
**SQLGetInfo** with the SQL\_CURSOR\_ROLLBACK\_BEHAVIOR and
SQL\_CURSOR\_COMMIT\_BEHAVIOR options. For more information, see the following
paragraphs and also see [Effect of Transactions on Cursors and Prepared
Statements](../develop-app/effect-of-transactions-on-cursors-and-prepared-statements).

If the SQL\_CURSOR\_ROLLBACK\_BEHAVIOR or SQL\_CURSOR\_COMMIT\_BEHAVIOR value
equals SQL\_CB\_DELETE, **SQLEndTran** closes and deletes all open cursors on
all statements associated with the connection and discards all pending results.
**SQLEndTran** leaves any statement present in an allocated (unprepared) state;
the application can reuse them for subsequent SQL requests or can call
**SQLFreeStmt** or **SQLFreeHandle** with a *HandleType* of SQL\_HANDLE\_STMT to
deallocate them.

If the SQL\_CURSOR\_ROLLBACK\_BEHAVIOR or SQL\_CURSOR\_COMMIT\_BEHAVIOR value
equals SQL\_CB\_CLOSE, **SQLEndTran** closes all open cursors on all statements
associated with the connection. **SQLEndTran** leaves any statement present in a
prepared state; the application can call **SQLExecute** for a statement
associated with the connection without first calling **SQLPrepare**.

If the SQL\_CURSOR\_ROLLBACK\_BEHAVIOR or SQL\_CURSOR\_COMMIT\_BEHAVIOR value
equals SQL\_CB\_PRESERVE, **SQLEndTran** does not affect open cursors associated
with the connection. Cursors remain at the row they pointed to prior to the
call to **SQLEndTran**.

For drivers and data sources that support transactions, calling **SQLEndTran**
with either SQL\_COMMIT or SQL\_ROLLBACK when no transaction is active returns
SQL\_SUCCESS (indicating that there is no work to be committed or rolled back)
and has no effect on the data source.

When a driver is in autocommit mode, the Driver Manager does not call
**SQLEndTran** in the driver. **SQLEndTran** always returns SQL\_SUCCESS
regardless of whether it is called with a *CompletionType* of SQL\_COMMIT or
SQL\_ROLLBACK.

Drivers or data sources that do not support transactions (**SQLGetInfo**
*option* SQL\_TXN\_CAPABLE is SQL\_TC\_NONE) are effectively always in autocommit
mode and therefore always return SQL\_SUCCESS for **SQLEndTran** whether or not
they are called with a *CompletionType* of SQL\_COMMIT or SQL\_ROLLBACK. Such
drivers and data sources do not actually roll back transactions when requested
to do so.

### Argument rules

- *HandleType* "Contains either SQL_HANDLE_ENV (if *Handle* is an environment
  handle) or SQL_HANDLE_DBC (if *Handle* is a connection handle)."
- *Handle* is "of the type indicated by *HandleType*, indicating the scope of
  the transaction."
- *CompletionType* is "One of the following two values: SQL_COMMIT
  SQL_ROLLBACK."

Suspended State and Related Functions are not reproduced: this host implements
no asynchronous execution and no transaction support, so it never suspends a
connection and never honors `SQLCancelHandle` against this function.

## Reference-derived spec

This is a **reference-derived host-local entrypoint**. There is no SQL Server
capture and none is needed: the driver is autocommit-only (`SQL_ATTR_AUTOCOMMIT`
accepts only `SQL_AUTOCOMMIT_ON`; off is `HYC00`), `SQLEndTran` is host-local,
and there is no wire change. No `ScenarioDefinition` is added,
`test-data/expected/function-baselines.json` and `query-baselines.json` are
unchanged, `REQUIRED_SCENARIOS` is unchanged, and `tools/sqlserver-baseline/`
is not edited. The test of record is the direct-FFI ABI test
`end_tran_through_the_dll` plus the `SQLGetFunctions` count assertions.

## Host behavior contract (pinned)

**Validation order** (the reference is silent; this order is pinned here):

1. Null token, or a token absent from the handle registry (freed, stale, or
   bogus) -> `SQL_INVALID_HANDLE`, no diagnostic.
2. `HandleType` other than `SQL_HANDLE_ENV`/`SQL_HANDLE_DBC` ->
   `SQL_ERROR`/`HY092`, diagnostic on the resolved handle's own diagnostics.
3. A live token whose kind is not the requested `HandleType` ->
   `SQL_INVALID_HANDLE`, no diagnostic.
4. `CompletionType` other than `SQL_COMMIT` (0) / `SQL_ROLLBACK` (1) ->
   `SQL_ERROR`/`HY012`, diagnostic on the resolved handle.
5. `HandleType` = `SQL_HANDLE_DBC` and the connection's `connected` flag is
   false (never connected, disconnected, or a failed connect) ->
   `SQL_ERROR`/`08003`, diagnostic on the DBC.
6. Otherwise `SQL_SUCCESS`; clear the resolved handle's diagnostics.

`SQL_HANDLE_DBC` with a connected handle and either completion type is a
documented no-op that returns `SQL_SUCCESS` (autocommit / no-transaction
paragraphs). `SQL_HANDLE_ENV` always succeeds: the driver has no active
transaction on any connection, and the call is host-local, so it also succeeds
for a config-failed ENV allocated from an unusable configuration and for an
ENV with no connections.

**No statement effect.** `SQLEndTran` touches no cursor, statement, result
page, binding, or prepared state. `SQLGetInfo(SQL_CURSOR_COMMIT_BEHAVIOR)` and
`SQLGetInfo(SQL_CURSOR_ROLLBACK_BEHAVIOR)` are not implemented (`HYC00`), so
the reference leaves cursor behavior driver-defined; this host behaves like
`SQL_CB_PRESERVE`: an open cursor keeps its position and buffered page, a
prepared statement stays prepared, and bindings/counts are unchanged.

**Diagnostics.** A successful call clears the resolved handle's diagnostics. A
`HY092` or `HY012` error posts on the resolved token's own handle (the DBC for
a DBC token, the ENV for an ENV token; a live STMT token with
`HandleType = SQL_HANDLE_STMT` posts on the STMT). `SQL_INVALID_HANDLE` posts
nothing. No sidecar frame is sent on any path; there is no wire message, no
`DriverApi` method, and no transport failure mode.

## Scenarios

No `ScenarioDefinition` is added. Each row is a host/ABI scenario; `replay` is
`none` for every row because none enters the captured replay set, and
`portability` is `portable` except the invalid-handle rows, which are `dm`
(reference-only: the Driver Manager gates them for DM callers). All rows are
exercised in `sdk/abi-tests/tests/exports.rs::end_tran_through_the_dll` unless
noted.

| Scenario | What it proves | Replay / portability | Test step |
|---|---|---|---|
| `end_tran_commit_connected` | `SQL_COMMIT` on a connected DBC is a no-op `SQL_SUCCESS` and clears that DBC's diagnostics. | none / portable | 3 |
| `end_tran_rollback_connected` | `SQL_ROLLBACK` on a connected DBC is the same no-op. | none / portable | 3 |
| `end_tran_repeat_noop` | Repeated commit/rollback calls stay `SQL_SUCCESS` (idempotent). | none / portable | 3 |
| `end_tran_unconnected_dbc` | An allocated-but-never-connected DBC is `SQL_ERROR`/`08003`. | none / portable | 3 |
| `end_tran_disconnected_dbc` | A DBC after `SQLDisconnect` is `SQL_ERROR`/`08003`. | none / portable | 4 |
| `end_tran_env_with_connected_connection` | ENV scope with at least one connected DBC is `SQL_SUCCESS`. | none / portable | 5 |
| `end_tran_env_with_unconnected_connection` | ENV scope when no connection is connected succeeds; inactive connections do not matter. | none / portable | 5 |
| `end_tran_env_empty` | An ENV with no connections succeeds. | none / portable | 6 |
| `end_tran_env_config_failed` | An ENV allocated from an unusable configuration succeeds (host-local, no sidecar). | none / portable | 2 |
| `end_tran_env_multiple_connections` | ENV scope over two connected DBCs succeeds and leaves both untouched. | none / portable | 5 |
| `end_tran_invalid_completion_code` | `CompletionType` 2 and -1 are `SQL_ERROR`/`HY012`, before the connected check. | none / portable | 9 |
| `end_tran_invalid_handle_type` | `HandleType` 0, `SQL_HANDLE_STMT`, and 99 are `SQL_ERROR`/`HY092`. | none / portable | 10 |
| `end_tran_type_mismatch` | `HandleType` DBC with an ENV token, and ENV with a DBC token, are `SQL_INVALID_HANDLE`. | none / dm | 11 |
| `end_tran_null_handle` | A null token is `SQL_INVALID_HANDLE` with no diagnostic. | none / dm | 11 |
| `end_tran_freed_handle` | Freed DBC and ENV tokens are `SQL_INVALID_HANDLE` with no diagnostic. | none / dm | 11 |
| `end_tran_precedence` | Invalid token beats `HY092`/`HY012`; `HY092` beats `HY012`; `HY012` beats `08003`. | none / portable | 12 |
| `end_tran_preserves_open_cursor` | An open cursor, its position, `SQLNumResultCols`, `SQLRowCount`, and `SQLGetData` survive commit/rollback. | none / portable | 7 |
| `end_tran_preserves_prepared_state` | A prepared statement stays prepared and re-executes without `SQLPrepare`. | none / portable | 8 |
| `end_tran_diagnostics` | Success clears the resolved handle; `HY012`/`HY092` post on it; invalid handles post nothing. | none / portable | 13 |
| `end_tran_get_functions` | Id 1005 is `SQL_TRUE`; the ODBC3 bit is set; `set_bits` 56; the ODBC2 array and `SQL_API_SQLTRANSACT` (23) are unchanged. | none / portable | 14 |
| `end_tran_export_surface` | `SQLEndTran` is in the exported-symbols list and the DLL export table; `SQLTransact` is not exported. | none / portable | 1 |

The mechanical replay rules apply to `ScenarioDefinition`s only, so these rows
carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY` table and the
pinned flex/portable set do not change.

## Expected outcomes

Setup: allocate the ENV, set `SQL_ATTR_ODBC_VERSION` to 3, allocate the DBC,
`SQLDriverConnect` with `DSN=mock;` (`SQL_NTS`, 128-byte output), and allocate
statements under a connected DBC. "Diagnostic" means the resolved handle's
first `SQLGetDiagRec` record.

| Call | Condition | Return | SQLSTATE | Effect |
|---|---|---|---|---|
| `SQLEndTran(SQL_HANDLE_DBC, dbc, SQL_COMMIT)` | connected | `SQL_SUCCESS` | — | no wire; DBC diagnostics cleared |
| `SQLEndTran(SQL_HANDLE_DBC, dbc, SQL_ROLLBACK)` | connected | `SQL_SUCCESS` | — | no wire; DBC diagnostics cleared |
| repeated commit/rollback | connected | `SQL_SUCCESS` | — | idempotent |
| `SQLEndTran(SQL_HANDLE_DBC, dbc, SQL_COMMIT)` | allocated, never connected | `SQL_ERROR` | `08003` | DBC diagnostic |
| `SQLEndTran(SQL_HANDLE_DBC, dbc, SQL_ROLLBACK)` | after `SQLDisconnect` | `SQL_ERROR` | `08003` | DBC diagnostic |
| `SQLEndTran(SQL_HANDLE_ENV, env, SQL_COMMIT)` | one connected DBC | `SQL_SUCCESS` | — | no statement effect |
| `SQLEndTran(SQL_HANDLE_ENV, env, SQL_ROLLBACK)` | only unconnected DBCs | `SQL_SUCCESS` | — | no statement effect |
| `SQLEndTran(SQL_HANDLE_ENV, env, SQL_COMMIT)` | no DBCs | `SQL_SUCCESS` | — | ENV diagnostics cleared |
| `SQLEndTran(SQL_HANDLE_ENV, env, SQL_COMMIT)` | config-failed ENV | `SQL_SUCCESS` | — | no sidecar |
| `SQLEndTran(SQL_HANDLE_ENV, env, SQL_ROLLBACK)` | two connected DBCs, two open cursors | `SQL_SUCCESS` | — | both cursors and counts unchanged |
| `SQLEndTran(SQL_HANDLE_DBC, dbc, 2)` | connected | `SQL_ERROR` | `HY012` | DBC diagnostic |
| `SQLEndTran(SQL_HANDLE_DBC, dbc, -1)` | connected | `SQL_ERROR` | `HY012` | DBC diagnostic |
| `SQLEndTran(SQL_HANDLE_ENV, env, 2)` | valid ENV | `SQL_ERROR` | `HY012` | ENV diagnostic |
| `SQLEndTran(SQL_HANDLE_DBC, dbc, SQL_COMMIT)` with `HandleType` 0/99 | valid DBC | `SQL_ERROR` | `HY092` | DBC diagnostic |
| `SQLEndTran(SQL_HANDLE_STMT, stmt, SQL_COMMIT)` | valid STMT token | `SQL_ERROR` | `HY092` | STMT diagnostic |
| `SQLEndTran(SQL_HANDLE_DBC, env, SQL_COMMIT)` | live ENV token, DBC type | `SQL_INVALID_HANDLE` | — | no diagnostic |
| `SQLEndTran(SQL_HANDLE_ENV, dbc, SQL_COMMIT)` | live DBC token, ENV type | `SQL_INVALID_HANDLE` | — | no diagnostic |
| `SQLEndTran(any, NULL, any)` | null token | `SQL_INVALID_HANDLE` | — | no diagnostic |
| `SQLEndTran(SQL_HANDLE_DBC, freed_dbc, SQL_COMMIT)` | freed DBC | `SQL_INVALID_HANDLE` | — | no diagnostic |
| `SQLEndTran(SQL_HANDLE_ENV, freed_env, SQL_COMMIT)` | freed ENV | `SQL_INVALID_HANDLE` | — | no diagnostic |
| null token, `HandleType` 99, `CompletionType` 99 | precedence | `SQL_INVALID_HANDLE` | — | token check first |
| live DBC, `HandleType` 99, `CompletionType` 99 | precedence | `SQL_ERROR` | `HY092` | type before completion |
| unconnected DBC, `HandleType` DBC, `CompletionType` 99 | precedence | `SQL_ERROR` | `HY012` | completion before connection |
| execute, fetch one row, commit, then `SQLNumResultCols`/`SQLFetch`/`SQLCloseCursor` | connected DBC | `SQL_SUCCESS` then `2`/`SQL_SUCCESS`/`SQL_SUCCESS` | — | cursor position preserved; no `HY010`/`24000` |
| `SQLPrepare`, rollback, then `SQLExecute` | connected DBC | `SQL_SUCCESS` | — | no re-prepare needed |
| `SQLSetConnectAttr(ACCESS_MODE, 99)` -> `HY024`, then commit | connected DBC | commit `SQL_SUCCESS` | — | `SQLGetDiagRec` returns `SQL_NO_DATA` |
| `SQLSetEnvAttr(unknown)` -> `HY092`, then `SQLEndTran(ENV)` | valid ENV | commit `SQL_SUCCESS` | — | ENV `SQLGetDiagRec` returns `SQL_NO_DATA` |
| `SQLGetFunctions(dbc, 1005, &supported)` | connected | `SQL_SUCCESS` | — | `SQL_TRUE` |
| `SQLGetFunctions(dbc, 999, bitmap)` | connected | `SQL_SUCCESS` | — | bit 1005 set; `set_bits` 56 |
| `SQLGetFunctions(dbc, 0, array)` | connected | `SQL_SUCCESS` | — | `array[23]` (`SQLTransact`) is `SQL_FALSE`; represented ids stay 39 |
| export table | loaded DLL | — | — | `SQLEndTran` present; `SQLTransact` absent |

Sentinel: no path returns `SQL_SUCCESS_WITH_INFO`, `SQL_STILL_EXECUTING`,
`SQL_NO_DATA`, or `SQL_NEED_DATA`; `SQLEndTran` returns only `SQL_SUCCESS`,
`SQL_ERROR`, and `SQL_INVALID_HANDLE`.

## Replay plan

- `DriverApi` methods needed: **none**. `SQLEndTran` is host-local and sends
  no wire message; `test-harness/src/lib.rs`,
  `test-harness/src/function_baseline_replay.rs`, `SUPPORTED_CALLS`, and
  `KNOWN_CALLS` are unchanged.
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). The
  `replayable_scenarios_are_the_expected_set` list is unchanged.
- `PENDING_REPLAY` entries this spec adds or removes: **none**.
- Per-scenario outcome: all 21 rows are green in the ABI test once the
  entrypoint lands; none is pending. The three `dm` rows are exercised by the
  direct-FFI test but do not enter the captured replay set.
- Assertions: direct `assert_eq!` in the ABI test for return codes and values;
  `diagnostic_state` for `08003`, `HY012`, and `HY092`. No `step_matches`
  changes.

## Export and surface expectations (coder)

- `sdk/abi-tests/exported-symbols.txt`: add `SQLEndTran` with **no** `direct`
  token (the client simulator does not dispatch it). This is the 83rd symbol.
  Do not add `SQLTransact`.
- `sdk/src/odbc/ffi/`: add the `SQLEndTran` export under
  `guard`/`guard_with_handle` with a `SAFETY` comment; place the behavior on
  the owning `Env`/`Dbc` (ADR 0003) and re-export it from `ffi/mod.rs`.
- `sdk/src/odbc/mod.rs`: define `SQL_COMMIT: SQLSMALLINT = 0` and
  `SQL_ROLLBACK: SQLSMALLINT = 1` (absent today).
- `sdk/src/odbc/functions.rs`: flip `SQL_API_SQLENDTRAN = 1005` to `true`
  (line 145) and add it to `exported_entrypoints_are_supported`. Leave
  `SQL_API_SQLTRANSACT = 23` `false`.
- `test-harness/tests/connection_get_functions.rs`: `set_bits` 55 -> 56; the
  comment "82 exported symbols over 53 supported ids" -> "83 exported symbols
  over 54 supported ids"; add 1005 to the supported-id checks. **`represented`
  stays 39** (see Conflicts).
- `sdk/abi-tests/tests/exports.rs`: add `EndTranFn`, the `SQL_API_SQLENDTRAN`
  constant, and `end_tran_through_the_dll`; optionally assert 1005 in
  `get_functions_through_the_dll`.
- `scripts/test.ps1`: **no edit needed.** It reads
  `sdk/abi-tests/exported-symbols.txt` through `Read-ExportList` (line 135)
  and compares set membership with the DLL export table.
- `docs/conformance-matrix.md`: "the 82 exports" -> 83; add an `SQLEndTran`
  row with the validation order, the no-op contract, `08003`/`HY012`/`HY092`,
  and the ABI test name.
- `docs/handoff.md`: line 29 "82 exports" -> 83; add `SQLEndTran` to the
  surface list.
- `DEVELOPMENT.md`: line 247 "82 exports" -> 83; the ABI test count
  (line 209) 59 -> 60 for the one new test.
- `.claude/rules/odbc-behavior.md`: the coder/architect add the behavior
  bullet (the tester does not edit `.claude/`): autocommit-only, connected DBC
  commit/rollback `SQL_SUCCESS`, ENV scope always `SQL_SUCCESS`, unconnected or
  disconnected DBC `08003`, bad `CompletionType` `HY012`, bad `HandleType`
  `HY092`, cursor/prepared state preserved, `HYC00` for the cursor-behavior
  `SQLGetInfo` options.

## Test plan

### `sdk/abi-tests/tests/exports.rs::end_tran_through_the_dll`

One sectioned test, under `CONFIG_ENV_LOCK` + `EnvGuard` like the other
direct-FFI tests. Resolve `SQLAllocHandle`, `SQLFreeHandle`, `SQLSetEnvAttr`,
`SQLDriverConnect`, `SQLDisconnect`, `SQLExecDirect`, `SQLFetch`,
`SQLGetData`, `SQLNumResultCols`, `SQLRowCount`, `SQLPrepare`, `SQLExecute`,
`SQLSetConnectAttr`, `SQLGetDiagRec`, `SQLGetFunctions`, and `SQLEndTran`
(`unsafe extern "system" fn(i16, SqlHandle, i16) -> SqlReturn`).

1. **Export surface.** The generic `exports_all_entrypoints`,
   `exports_match_the_checked_in_list`, and `export_list_is_well_formed` tests
   cover the new symbol; also assert the `library.get(b"SQLEndTran\0")`
   resolution.
2. **Config-failed ENV.** With `FLEX_ODBC_CONFIG` on `unusable_config`
   (reuse `config_failed_handles`), `SQLEndTran(SQL_HANDLE_ENV, env, SQL_COMMIT)`
   -> `SQL_SUCCESS`; also the allocated DBC under it is unconnected ->
   `08003`. Free the DBC and ENV.
3. **Connected and unconnected DBC.** Under the mock config, allocate ENV,
   set version 3, allocate two DBCs. Call commit and rollback on the
   unconnected DBC -> `08003`. Connect the other DBC and call commit,
   rollback, commit, rollback -> `SQL_SUCCESS` each.
4. **Disconnected DBC.** Free the statements, `SQLDisconnect`, then rollback
   -> `SQL_ERROR`/`08003`.
5. **ENV scope.** With one connected and one unconnected DBC,
   `SQLEndTran(SQL_HANDLE_ENV, env, SQL_COMMIT)` and `SQL_ROLLBACK` ->
   `SQL_SUCCESS`; disconnect the connected DBC and repeat -> `SQL_SUCCESS`.
   Repeat with two connected DBCs.
6. **Empty ENV.** Allocate a fresh ENV, set version 3, call commit/rollback
   with no DBC -> `SQL_SUCCESS`; free it.
7. **Cursor preservation.** Allocate a STMT under a connected DBC,
   `SQLExecDirect("select customer_id, name from customers order by customer_id")`,
   `SQLFetch` one row, then commit/rollback. Assert `SQLNumResultCols` is 2,
   the next `SQLFetch` is `SQL_SUCCESS` (not `SQL_ERROR`/`HY010`),
   `SQLGetData` reads the current row, `SQLRowCount` is unchanged, and
   `SQLCloseCursor` is `SQL_SUCCESS`.
8. **Prepared state.** `SQLPrepare` the same query, rollback, then
   `SQLExecute` -> `SQL_SUCCESS`; `SQLNumResultCols` 2; `SQLCloseCursor`.
9. **Invalid `CompletionType`.** On the connected DBC, 2 and -1 ->
   `SQL_ERROR`/`HY012`; on the ENV, 2 -> `HY012` on the ENV.
10. **Invalid `HandleType`.** On a valid DBC token, `HandleType` 0, 3, and 99
    -> `SQL_ERROR`/`HY092` on the DBC; on a valid STMT token with
    `HandleType` 3 -> `HY092` on the STMT.
11. **Invalid handles.** Null -> `SQL_INVALID_HANDLE`; a freed DBC and a
    freed ENV token -> `SQL_INVALID_HANDLE`; `HandleType` DBC with an ENV
    token and `HandleType` ENV with a DBC token -> `SQL_INVALID_HANDLE`.
    Assert `SQLGetDiagRec` returns `SQL_NO_DATA` on the live token for the
    null/freed cases.
12. **Precedence.** Null + bad `HandleType` + bad `CompletionType` ->
    `SQL_INVALID_HANDLE`; freed DBC + bad `HandleType` -> `SQL_INVALID_HANDLE`;
    live DBC + bad `HandleType` + bad `CompletionType` -> `HY092`; unconnected
    DBC + valid `HandleType` + bad `CompletionType` -> `HY012` (not `08003`).
13. **Diagnostics.** Post `HY024` on the DBC with
    `SQLSetConnectAttr(SQL_ATTR_ACCESS_MODE, 99)` and `HY092` on the ENV with
    an unknown `SQLSetEnvAttr`; a successful `SQLEndTran` on each clears that
    handle (`SQLGetDiagRec` -> `SQL_NO_DATA`). Assert `HY012`/`HY092` records
    from steps 9-10 live on the resolved handle.
14. **`SQLGetFunctions`.** On the connected DBC, id 1005 -> `SQL_TRUE`; the
    ODBC3 bitmap bit is set; `set_bits` is 56; the ODBC2 array entry 23
    (`SQLTransact`) is `SQL_FALSE`. The harness
    `connection_get_functions` pins the same counts.
15. **Teardown.** Free the STMTs, DBCs, and ENVs; remove
    `FLEX_ODBC_CONFIG`.

No unit test is required beyond the `functions.rs` supported-list update; the
behavior is host-local and fully exercised through the DLL.

## Conflicts / pending

- **Plan count conflict: the ODBC2 array count does not move.** The brief says
  "the ODBC2 array supported count 39 -> 40". The checked-in code says
  otherwise: `test-harness/tests/connection_get_functions.rs:196-198` asserts
  "Only the supported ids below 100 are representable in this array" and
  `assert_eq!(represented, 39)`. `SQL_API_SQLENDTRAN` is 1005 (above 100), so
  the ODBC2 array cannot represent it (the same rule already excludes
  `SQL_API_SQLCANCELHANDLE` 1550). The correct expectation is **39
  unchanged**; changing it to 40 would fail. This spec pins 39. The architect
  should correct the brief; no behavior is in question.
- **`08003` is marked (DM) in the reference.** The host enforces it directly
  for direct-FFI callers, as it already does for `SQLGetInfo`'s pre-connect
  `08003` and `SQLDisconnect`. This is a host choice, not a capture conflict.
- **Cursor behavior is driver-defined.** `SQLGetInfo` returns `HYC00` for
  `SQL_CURSOR_COMMIT_BEHAVIOR` and `SQL_CURSOR_ROLLBACK_BEHAVIOR`, so the
  reference does not select `SQL_CB_DELETE`/`CLOSE`/`PRESERVE`. The host picks
  the `SQL_CB_PRESERVE` behavior (no effect). No capture exists and none is
  needed.
- **Shared environments are not represented.** The reference's shared-
  environment `HY092` note cannot be tested because every host ENV handle is
  unshared. No path returns `HY092` for a shared environment.
- **Diagnostics location is a host choice.** The reference does not say where
  a driver-visible `HY092`/`HY012` diagnostic lands. This spec pins the
  resolved token's own handle and no diagnostic for `SQL_INVALID_HANDLE`.
- **Not produced (documented, not tested):** `01000`, `08007`, `25S01`,
  `25S02`, `25S03`, `40001`, `40002`, `HY001`, `HY008`, `HY010`, `HY013`,
  `HY115`, `HY117`, `HYT01`, `IM001`, `IM017`, `IM018`. There is no
  transaction, no async execution, no suspend state, and no error path that
  allocates or times out. `HYC00` is not produced either: this host's
  `SQL_ROLLBACK` is a supported no-op, not an unsupported operation.
- **`SQL_TXN_CAPABLE` is `HYC00`.** The no-transaction paragraph's
  `SQL_TXN_CAPABLE = SQL_TC_NONE` probe is unavailable; the autocommit-mode
  paragraph and the `SQL_ATTR_AUTOCOMMIT`-only-`ON` policy are the basis for
  the always-`SQL_SUCCESS` contract.
- **`SQL_SUCCESS_WITH_INFO` and `SQL_STILL_EXECUTING` are never returned.**
  No warning is posted and there is no asynchronous mode.
- **No SQL Server capture.** `test-data/expected/`, `REQUIRED_SCENARIOS`,
  `tools/sqlserver-baseline/`, and the golden replay set are unchanged.
  `docs/deferred.md` gets no entry: there is no reference/capture deviation.
