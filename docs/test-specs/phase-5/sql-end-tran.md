# SQLEndTran (Phase 5)

## Reference

- [SQLEndTran function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlendtran-function?view=sql-server-ver17)
  (fetched 2026-12-07)
- [SQLSetConnectAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetconnectattr-function?view=sql-server-ver17)
  (`SQL_ATTR_AUTOCOMMIT`; the shipped sidecars accept only `SQL_AUTOCOMMIT_ON`,
  and a transaction-capable sidecar accepts OFF/ON under ADR 0036)
- [SQLDisconnect function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldisconnect-function?view=sql-server-ver17)
  (`25000` with an active transaction)
- [SQLGetInfo function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  (`SQL_TXN_CAPABLE`, `SQL_SQL_CONFORMANCE`, `SQL_CURSOR_COMMIT_BEHAVIOR`,
  `SQL_CURSOR_ROLLBACK_BEHAVIOR`, `SQL_DEFAULT_TXN_ISOLATION`,
  `SQL_TXN_ISOLATION_OPTION`)
- [Auto-Commit Mode](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/auto-commit-mode?view=sql-server-ver17),
  [Commit Mode](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/commit-mode?view=sql-server-ver17),
  [Effect of Transactions on Cursors and Prepared Statements](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/effect-of-transactions-on-cursors-and-prepared-statements?view=sql-server-ver17)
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

Suspended State and Related Functions are not reproduced: the host advertises
`SQL_DRIVER_ODBC_VER` `"03.50"`, below the reference's 3.8 threshold, so the
suspended-state condition ("The driver is ODBC version 3.8, or later") never
holds; no asynchronous mode exists either. The shipped path sends no request,
so cancel cannot affect it; the forward path is a connection-scoped request and
can be cancelled (`HY008`, see below).

### Companion reference facts (ADR 0036)

Verbatim from the companion pages above.

- **SQLSetConnectAttr, `SQL_ATTR_AUTOCOMMIT`:** `SQL_AUTOCOMMIT_OFF` selects
  manual-commit mode and `SQL_AUTOCOMMIT_ON` selects autocommit mode (the
  default). "Any open transactions on the connection are committed when
  SQL\_ATTR\_AUTOCOMMIT is set to SQL\_AUTOCOMMIT\_ON to change from
  manual-commit mode to autocommit mode." For `SQL_ATTR_TXN_ISOLATION`, the
  application must call **SQLEndTran** before changing the level; a change
  while a transaction is open is `HY011` ("Attribute cannot be set now").
- **SQLDisconnect:** "If an application calls SQLDisconnect while there is an
  incomplete transaction associated with the connection handle, the driver
  returns SQLSTATE 25000 (Invalid transaction state), indicating that the
  transaction is unchanged and the connection is open. An incomplete
  transaction is one that has not been committed or rolled back with
  **SQLEndTran**." The diagnostics row adds "The transaction remains active."
- **Connection timeout SQLSTATE conflict:** the `SQLSetConnectAttr`
  `SQL_ATTR_CONNECTION_TIMEOUT` description says the driver should return
  `HYT00`, while the `SQLEndTran` and `SQLDisconnect` diagnostics rows name
  `HYT01`. The function-specific `HYT01` row wins (consistent with the existing
  `SQLDisconnect` rule).
- **SQLGetInfo:**
  - `SQL_TXN_CAPABLE` (46): "SQL\_TC\_NONE = Transactions not supported."
    `SQL_TC_DML` (1), `SQL_TC_ALL` (2), `SQL_TC_DDL_COMMIT` (3), and
    `SQL_TC_DDL_IGNORE` (4) are the other values. "(Because support of
    transactions is mandatory in SQL-92, a SQL-92 conformant driver [any
    level] will never return SQL\_TC\_NONE.)"
  - `SQL_SQL_CONFORMANCE` (118): `SQL_SC_SQL92_ENTRY` (1),
    `SQL_SC_FIPS127_2_TRANSITIONAL` (2), `SQL_SC_SQL92_INTERMEDIATE` (4),
    `SQL_SC_SQL92_FULL` (8); no "no conformance" constant is defined.
  - `SQL_DEFAULT_TXN_ISOLATION` (26): "the default transaction isolation level
    supported by the driver or data source, or zero if the data source does
    not support transactions."
  - `SQL_TXN_ISOLATION_OPTION` (72): "A SQL-92 Entry level-conformant driver
    will always return SQL\_TXN\_SERIALIZABLE as supported."
  - `SQL_CURSOR_COMMIT_BEHAVIOR` (23) and `SQL_CURSOR_ROLLBACK_BEHAVIOR` (24)
    select `SQL_CB_DELETE`, `SQL_CB_CLOSE`, or `SQL_CB_PRESERVE` (preserve open
    cursors and prepared state).

## Reference-derived spec

This is a **reference-derived entrypoint**. There is no SQL Server capture and
none is needed: no `ScenarioDefinition` is added,
`test-data/expected/function-baselines.json` and `query-baselines.json` are
unchanged, `REQUIRED_SCENARIOS` is unchanged, and `tools/sqlserver-baseline/`
is not edited. The test of record is the direct-FFI ABI test
`end_tran_through_the_dll` plus the `SQLGetFunctions` count assertions.

The spec carries two layers:

- **Shipped contract (autocommit-only).** Every sidecar today accepts only
  `SQL_AUTOCOMMIT_ON` (off is `HYC00`), `SQLEndTran` is host-local, and no
  sidecar frame is sent. The validation order, the 22 shipped scenarios, and
  the current ABI test below describe this layer. It stays as the
  capability-absent fallback.
- **ADR 0036 forwarding contract (follow-up task `end-tran-forwarding`).** A
  sidecar that advertises `HelloResponse.supports_transactions` (bit 23)
  receives a capability-gated `end_tran` request when the connection is in
  manual-commit mode; the host refuses `SQL_AUTOCOMMIT_OFF` locally with
  `HYC00` when bit 23 is absent, mirrors the sidecar-owned
  `SQL_ATTR_AUTOCOMMIT` value (On/Off/Unknown) only to decide whether to cross
  the wire, fans out on ENV scope, and honors `25000` on `SQLDisconnect` with
  an incomplete transaction. The forwarding scenarios and outcomes below are
  the contract for that task; they do not change the shipped behavior for a
  sidecar without the capability or for a connection in autocommit mode.

## Host behavior contract (pinned)

### Validation order (both layers)

The reference is silent on the ordering; this order is pinned here. Steps 1–5
are unchanged by ADR 0036; step 6 (`HY010` for `SQL_NEED_DATA`) is added to
both layers by ADR 0036:

1. Null token, or a token absent from the handle registry (freed, stale, or
   bogus) -> `SQL_INVALID_HANDLE`, no diagnostic.
2. `HandleType` other than `SQL_HANDLE_ENV`/`SQL_HANDLE_DBC` ->
   `SQL_ERROR`/`HY092`, diagnostic on the resolved handle's own diagnostics.
3. A live token whose kind is not the requested `HandleType` ->
   `SQL_INVALID_HANDLE`, no diagnostic.
4. `CompletionType` other than `SQL_COMMIT` (0) / `SQL_ROLLBACK` (1) ->
   `SQL_ERROR`/`HY012`, diagnostic on the resolved handle, before any
   connection check or request. There is no `SQL_COMMIT_AND_ROLLBACK` value;
   any other `CompletionType` is step 4.
5. `HandleType` = `SQL_HANDLE_DBC` and the connection's `connected` flag is
   false (never connected, disconnected, or a failed connect) ->
   `SQL_ERROR`/`08003`, diagnostic on the DBC.
6. `HandleType` = `SQL_HANDLE_DBC` and a statement on the connection is in
   `SQL_NEED_DATA` (the host's `has_pending_need_data` gate, the same one
   `SQLDisconnect` and `SQLSetConnectAttr` use) -> `SQL_ERROR`/`HY010`,
   diagnostic on the DBC, before any request. The reference's `HY010` row
   names this `SQL_NEED_DATA` clause and marks it (DM); the host enforces it
   for direct-FFI callers. It applies to the shipped and forward paths.
7. Routing: the shipped local no-op below, or the ADR 0036 forward path.

### Shipped contract (autocommit-only, current)

`SQL_HANDLE_DBC` with a connected handle and either completion type is a
documented no-op that returns `SQL_SUCCESS` (autocommit / no-transaction
paragraphs). `SQL_HANDLE_ENV` always succeeds: the driver has no active
transaction on any connection, and the call is host-local, so it also succeeds
for a config-failed ENV allocated from an unusable configuration and for an
ENV with no connections. No sidecar frame is sent on any path; there is no
wire message, no `DriverApi` method, and no transport failure mode.

### ADR 0036 forwarding contract (follow-up task `end-tran-forwarding`)

**Execution capability.** `transaction_capable(dbc)` is the DBC's bound
sidecar session's `supports_transactions` (`HelloResponse` field 23) alone;
`HelloRequest` field 17 is the host's request bit, set on every hello. Bit 19
(`supports_txn_capable`) is ADR 0027's reporting bit and stays the only gate
for `SQL_TXN_CAPABLE` reporting (no second reporting gate). Sidecar contract:
bit 23 is set only when the host bit is set and the sidecar implements
transaction control, and then bit 19 is also set and InfoType 46 answers 1–4;
a non-`NONE` InfoType 46 requires bit 23. Contract-violating combinations: bit
23 without bit 19 is execution-capable but `SQL_TXN_CAPABLE` reports the
`SQL_TC_NONE` fallback; bit 19 without bit 23 is not execution-capable.

**Local `HYC00` gate for `SQL_AUTOCOMMIT_OFF`.** A set of
`SQLSetConnectAttr(SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF)` on a connection
whose sidecar session lacks bit 23 is `SQL_ERROR`/`HYC00` with no request (and
no mirror or pre-connect record change), connected or pre-connect. The gate
uses the same effective-session resolution as the forwarded set (default
session before connect, bound session after) and runs before the request; on a
host-only (config-failed) environment there is no session, so the gate is
skipped and the existing no-transport mapping applies (`SQL_ERROR`/`08S01`),
as for every forwarded attribute (`sql-attributes.md`, host-only environment).
If the
default session advertises bit 23 but the bound session at connect does not,
the connect replay rejects the recorded OFF with `HYC00` and fails the connect.
`SQL_AUTOCOMMIT_ON` still forwards raw.

**Autocommit mirror.** The sidecar owns `SQL_ATTR_AUTOCOMMIT` (102) and
`SQL_ATTR_TXN_ISOLATION` (108) policy and read-back (ADR 0012 decision 3); the
host keeps a read-only tri-state mirror in `ConnectionAttributes` (On, Off,
Unknown; default On). A successful forwarded set (connected or pre-connect)
stores Off for `SQL_AUTOCOMMIT_OFF` and On otherwise; a non-success reply
leaves a known state unchanged; a timeout, cancel, transport failure, or
malformed/unexpected reply sets Unknown. A successfully replayed pre-connect
set updates it by the same rules. It resets to On on successful disconnect,
failed connect, release, and `restore_connections_on` (a transparent reopen
re-allocates the connection autocommit-ON with no transaction and loses the
transaction). It is never used for `SQLGetConnectAttr` and never changes the
attribute policy. `Off` and `Unknown` route to the forward/observing paths when
execution-capable; `On` routes to the no-op/notification paths.

**DBC scope.**

- `!transaction_capable(dbc)` or the mirror is `On`: clear the DBC diagnostics
  and return `SQL_SUCCESS` with no request (the shipped no-op; also the
  autocommit-mode rule).
- `transaction_capable(dbc)` and the mirror is `Off` or `Unknown`: send
  `EndTranRequest { connection_id, operation }` on the connection's
  connection-scoped request path under `SQL_ATTR_CONNECTION_TIMEOUT` (the same
  path as `get_info`, including the single `28000` refresh retry when both
  peers advertised `supports_auth_refresh`), with
  `END_TRAN_OPERATION_COMMIT` (1) for `SQL_COMMIT` and
  `END_TRAN_OPERATION_ROLLBACK` (2) for `SQL_ROLLBACK`. The reply uses a
  dedicated mapping (not the shared `map_reply`): `status = ERROR` or
  `success = false` is `SQL_ERROR`, `SUCCESS` is `SQL_SUCCESS`,
  `SUCCESS_WITH_INFO` is a warning, `NO_DATA` is an unexpected reply.

| Reply / failure | Return | SQLSTATE / effect |
|---|---|---|
| `OperationResponse` `SUCCESS` | `SQL_SUCCESS` | clear DBC diagnostics |
| `OperationResponse` `SUCCESS_WITH_INFO` | `SQL_SUCCESS_WITH_INFO` | post reply SQLSTATE (default `01000`) and diagnostics on the DBC |
| `OperationResponse` `ERROR` or `success = false` | `SQL_ERROR` | sidecar SQLSTATE (empty -> `HY000`), message, diagnostics on the DBC; sidecar-supplied `25S01`/`25S02`/`25S03`/`40001`/`40002`/`HYC00` pass through |
| `OperationResponse` `NO_DATA` | `SQL_ERROR` | `HY000`; unexpected reply (sidecar must answer `SUCCESS`) |
| unexpected response body or malformed body | `SQL_ERROR` | `HY000`; session stays usable |
| missed `SQL_ATTR_CONNECTION_TIMEOUT` deadline | `SQL_ERROR` | `HYT01`; session stays usable |
| cancelled (`IpcError::Cancelled`, or a sidecar `HY008` reply) | `SQL_ERROR` | `HY008`; transaction outcome unknown; mirror unchanged |
| transport failure | `SQL_ERROR` | `08007` (connection failure during transaction, outcome unknown); sidecar shut down |

The host synthesizes no `25S01`/`25S02`/`25S03` (no global transaction or
two-phase commit); a sidecar-supplied value passes through.

**ENV scope.** Snapshot the live DBC handles in ascending handle-id order
without holding a registry or object lock across a round trip; resolve each
fresh before its turn. Skip unconnected DBCs, DBCs whose mirror is `On`, and
DBCs whose sidecar is not transaction-capable. If none is eligible (empty ENV,
config-failed ENV, or only ineligible connections), clear the ENV diagnostics
and return `SQL_SUCCESS` with no request. Otherwise send one `EndTranRequest`
per eligible connection sequentially through its own connection-scoped path
and deadline:

- An eligible connection with a statement in `SQL_NEED_DATA` gets no request
  and counts as a per-connection `HY010` failure; the fan-out continues.
- A per-connection failure reply posts its SQLSTATE/message/diagnostics on
  that DBC and the fan-out continues; a malformed reply is `HY000` on that DBC,
  a cancelled request is `HY008` on that DBC, and both continue. The first
  failure in order is retained for the ENV.
- A per-connection timeout (`HYT01`) posts on that DBC and on the ENV and
  stops the fan-out; remaining connections keep their transactions untouched.
  This stop is a recorded deviation from the reference's "attempt ... on all
  connections" (see Conflicts).
- A transport failure (`08007`) marks only that DBC's bound session failed:
  the failure posts on that DBC, later DBCs bound to the same failed session
  are skipped (each receives the same `08007` record without a request), and
  the fan-out continues for DBCs bound to other sessions.
- Aggregate: no failure and no warning -> `SQL_SUCCESS`, clear ENV
  diagnostics; warning(s) only -> `SQL_SUCCESS_WITH_INFO`, first warning on
  the ENV (each stays on its DBC); at least one failure -> `SQL_ERROR`, first
  failure's SQLSTATE/message on the ENV, each failed DBC keeps its own
  diagnostic so the application can call `SQLGetDiagRec` per connection. An
  error takes precedence over a warning.

**No statement effect.** `SQLEndTran` touches no cursor, statement, result
page, binding, or prepared state on either path.
`SQLGetInfo(SQL_CURSOR_COMMIT_BEHAVIOR)` and
`SQLGetInfo(SQL_CURSOR_ROLLBACK_BEHAVIOR)` return the host-owned
`SQL_CB_PRESERVE`, so the reference leaves cursor behavior driver-defined and
this driver chooses preserve: an open cursor keeps its position and buffered
page, a prepared statement stays prepared, and bindings/counts are unchanged.
A transaction-capable sidecar must preserve open cursor snapshots and prepared
statements across `end_tran`.

**Diagnostics.** A successful call clears the resolved handle's diagnostics. A
`HY092`, `HY012`, or `HY010` error posts on the resolved token's own handle
(the DBC for a DBC token, the ENV for an ENV token; a live STMT token with
`HandleType = SQL_HANDLE_STMT` posts on the STMT). `SQL_INVALID_HANDLE` posts
nothing. A forwarded error posts on the failing DBC and, for ENV scope, the
first failure also on the ENV. `SQL_SUCCESS_WITH_INFO` is possible only on the
forward path (a warning from the sidecar); the local no-op never returns it.

**`SQLDisconnect` with an active transaction.** For a transaction-capable
connection whose autocommit mirror is `Off` or `Unknown`, `SQLDisconnect` sends
`disconnect` on the normal connection-scoped request path
(`request_with_connection`, no `28000` refresh retry; not the deferred
notification path) under `SQL_ATTR_CONNECTION_TIMEOUT`. The observing path is
deliberately blocking: it waits behind another connection's in-flight request
on the environment's data slot and can return `HYT01` where the notification
path would return `SQL_SUCCESS`. A reply `success = false,
sql_state = "25000"` (an incomplete transaction: not committed or rolled back
with `SQLEndTran`) returns `SQL_ERROR`/`25000` on the DBC and keeps the
connection connected with its statements, descriptors, transaction, and mirror
unchanged. Any other failure reply keeps the existing `01002` teardown rule; a
missed deadline is `HYT01` with the connection active; a successful disconnect
tears down and resets the mirror to On. Every other connection (mirror `On` or
not transaction-capable) keeps the notification-only path and behavior
unchanged.

**InfoTypes.** `SQL_TXN_CAPABLE` keeps the ADR 0027 mechanism: a
transaction-capable sidecar answers 1–4 and the host reports it; an
autocommit-only sidecar answers `SQL_TC_NONE` or withholds bit 19.
`SQL_SQL_CONFORMANCE` stays the host-owned `SQL_SC_SQL92_ENTRY` constant for
every DBC (including before connect). With a transaction-capable sidecar the
`SQL_TXN_CAPABLE` SQL-92 sentence is satisfied; the SQL-92 Entry requirements
for InfoTypes 26/72 remain unmet until Slice 3 (see Conflicts). With an
autocommit-only sidecar the pre-existing `SQL_SC_SQL92_ENTRY` + `SQL_TC_NONE`
deviation stands. `SQL_DEFAULT_TXN_ISOLATION` (26) and
`SQL_TXN_ISOLATION_OPTION` (72) are connection-required reference defaults (0),
not host-owned, and require an open connection (`08003` before connect);
`SQL_ATTR_TXN_ISOLATION` stays sidecar-owned forwarded, and a
transaction-capable sidecar answers `HY011` for an isolation change while a
transaction is open.

## Scenarios

No `ScenarioDefinition` is added. Each row is a host/ABI scenario; `replay` is
`none` for every row because none enters the captured replay set, and
`portability` is `portable` except the invalid-handle rows, which are `dm`
(reference-only: the Driver Manager gates them for DM callers). All rows are
exercised in `sdk/abi-tests/tests/connect.rs::end_tran_through_the_dll` unless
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
| `end_tran_need_data_hy010` | A DBC with a statement in `SQL_NEED_DATA` is `SQL_ERROR`/`HY010` before any request (ADR 0036 adds this to both layers; shipped test step added in Slice 1). | none / portable | 12 |
| `end_tran_preserves_open_cursor` | An open cursor, its position, `SQLNumResultCols`, `SQLRowCount`, and `SQLGetData` survive commit/rollback. | none / portable | 7 |
| `end_tran_preserves_prepared_state` | A prepared statement stays prepared and re-executes without `SQLPrepare`. | none / portable | 8 |
| `end_tran_diagnostics` | Success clears the resolved handle; `HY012`/`HY092` post on it; invalid handles post nothing. | none / portable | 13 |
| `end_tran_get_functions` | Id 1005 is `SQL_TRUE`; the ODBC3 bit is set; `set_bits` 56; the ODBC2 array and `SQL_API_SQLTRANSACT` (23) are unchanged. | none / portable | 14 |
| `end_tran_export_surface` | `SQLEndTran` is in the exported-symbols list and the DLL export table; `SQLTransact` is not exported. | none / portable | 1 |

The mechanical replay rules apply to `ScenarioDefinition`s only, so these rows
carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY` table and the
pinned flex/portable set do not change.

### Forwarding scenarios (ADR 0036; follow-up task `end-tran-forwarding`)

These rows are the contract for the follow-up implementation and are not yet
exercised by the shipped ABI test. They use the mock in transaction mode
(`MOCK_SIDECAR_TRANSACTIONS=1`, host bit 17 advertised) unless the row names a
fixture. `replay` is `none`; `portability` is `portable` except the one
Driver-Manager-gated row.

| Scenario | What it proves | Replay / portability | Owner |
|---|---|---|---|
| `end_tran_forward_commit_manual` | `SQL_COMMIT` on a connected DBC with autocommit OFF and execution capability sends `end_tran` commit and returns `SQL_SUCCESS`. | none / portable | ABI + unit |
| `end_tran_forward_rollback_manual` | `SQL_ROLLBACK` sends `end_tran` rollback and returns `SQL_SUCCESS`. | none / portable | ABI + unit |
| `end_tran_forward_autocommit_on_no_wire` | Mirror ON sends no `end_tran` and returns `SQL_SUCCESS` even when the sidecar is transaction-capable. | none / portable | ABI + unit |
| `end_tran_forward_capability_absent_no_wire` | Sidecar without bit 23 keeps the local no-op and refuses autocommit OFF locally with `HYC00` (no request; mirror and pre-connect record unchanged). | none / portable | ABI + unit |
| `end_tran_forward_autocommit_off_gate_pre_connect` | A pre-connect OFF on a non-capable effective session is `HYC00` at set time with no request; if the default session is capable but the bound session at connect is not, replay rejects the recorded OFF with `HYC00` and fails the connect. | none / portable | ABI + unit |
| `end_tran_forward_autocommit_off_then_on_commits` | `SQLSetConnectAttr(AUTOCOMMIT, OFF)` stores OFF (getter returns OFF); setting ON commits and returns ON; the mirror follows only successful sets and is On/Off/Unknown. | none / portable | ABI |
| `end_tran_forward_unknown_mirror_forwards` | A timed-out, cancelled, transport-failed, or malformed `SQL_AUTOCOMMIT` set leaves the mirror Unknown; `SQLEndTran` forwards `end_tran` and `SQLDisconnect` takes the observing path. | none / portable | unit |
| `end_tran_forward_failure_reply` | A failure reply (`40001`/`HYC00`) is `SQL_ERROR` with the sidecar SQLSTATE and diagnostics on the DBC. | none / portable | ABI + unit |
| `end_tran_forward_no_data_malformed` | `NO_DATA`, a non-operation reply, or a malformed body is `SQL_ERROR`/`HY000`; the session stays usable. | none / portable | ABI + unit |
| `end_tran_forward_timeout` | A missed `SQL_ATTR_CONNECTION_TIMEOUT` deadline is `SQL_ERROR`/`HYT01`; the session stays usable. | none / portable | unit |
| `end_tran_forward_cancel_hy008` | A cancelled forward request (`IpcError::Cancelled` or a sidecar `HY008` reply) is `SQL_ERROR`/`HY008`; the transaction outcome is unknown and the mirror is unchanged. | none / portable | unit |
| `end_tran_forward_transport_failure` | A transport failure is `SQL_ERROR`/`08007` (outcome unknown) and shuts the sidecar down. | none / portable | unit |
| `end_tran_forward_need_data_hy010` | A DBC with a statement in `SQL_NEED_DATA` is `SQL_ERROR`/`HY010` before any request, on both the shipped and forward paths. | none / portable | ABI + unit |
| `end_tran_forward_env_fan_out` | ENV scope sends one request per eligible DBC in ascending handle-id order, skips unconnected/autocommit-ON/non-capable DBCs, and returns `SQL_SUCCESS`. | none / portable | ABI + unit |
| `end_tran_forward_env_partial_failure` | One connection fails and the others succeed: ENV returns `SQL_ERROR` with the first failure on the ENV, each failed DBC keeps its diagnostic, and the fan-out continues. | none / portable | ABI + unit |
| `end_tran_forward_env_need_data` | An eligible ENV connection with a statement in `SQL_NEED_DATA` gets no request, counts as a per-connection `HY010` failure, and the fan-out continues. | none / portable | unit |
| `end_tran_forward_env_transport_per_session` | A transport failure posts `08007` on that DBC, skips later DBCs bound to the same failed session (each gets `08007`), and continues with DBCs bound to other sessions. | none / portable | unit |
| `end_tran_forward_env_warning` | A connection warns and none fails: ENV returns `SQL_SUCCESS_WITH_INFO` with the first warning on the ENV. | none / portable | unit |
| `end_tran_forward_env_no_eligible` | ENV with only autocommit-ON/unconnected connections, an empty ENV, or a config-failed ENV returns `SQL_SUCCESS` with no request. | none / portable | ABI + unit |
| `end_tran_forward_preserves_cursor_and_prepared` | Forwarded commit/rollback leaves the host cursor position, buffered page, prepared state, and bindings unchanged; the sidecar preserves its snapshot. | none / portable | ABI |
| `end_tran_disconnect_active_transaction_25000` | `SQLDisconnect` with autocommit OFF and an incomplete transaction returns `SQL_ERROR`/`25000`, keeps the connection and transaction active, and a later commit + disconnect succeeds. | none / portable | ABI |
| `end_tran_disconnect_observing_path_blocking` | The manual-commit disconnect uses the observing request path (`request_with_connection`); it waits behind an in-flight request on the data slot and can return `HYT01` where the notification path returns `SQL_SUCCESS`. | none / portable | unit |
| `end_tran_disconnect_other_failure_01002` | Any other disconnect failure reply (including a `28000` on the observing path) keeps `SQL_SUCCESS_WITH_INFO`/`01002` and local teardown. | none / portable | unit |
| `end_tran_isolation_change_open_txn_hy011` | `SQLSetConnectAttr(TXN_ISOLATION, ...)` while a transaction is open is `SQL_ERROR`/`HY011` in transaction mode. | none / portable | ABI |
| `end_tran_txn_capable_reported` | Transaction mode reports `SQL_TXN_CAPABLE` 1 (`SQL_TC_DML`) by default and the `MOCK_SIDECAR_TXN_CAPABLE` override; the host returns it; `SQL_SQL_CONFORMANCE` stays `SQL_SC_SQL92_ENTRY`. | none / portable | ABI |
| `end_tran_old_host_request_bit_absent` | With the host request bit 17 absent, the mock answers no bit 23, refuses OFF with `HYC00`, and reports `SQL_TC_NONE`. | none / portable | mock unit |
| `end_tran_invalid_completion_precedence` | `CompletionType` 2/-1 on a manual-commit connection is `HY012` before any request; no `SQL_COMMIT_AND_ROLLBACK` value exists. | none / dm | ABI + unit |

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
| `SQLEndTran(DBC, dbc, SQL_COMMIT)` | a statement on the DBC is in `SQL_NEED_DATA` | `SQL_ERROR` | `HY010` | DBC diagnostic; no request |
| execute, fetch one row, commit, then `SQLNumResultCols`/`SQLFetch`/`SQLCloseCursor` | connected DBC | `SQL_SUCCESS` then `2`/`SQL_SUCCESS`/`SQL_SUCCESS` | — | cursor position preserved; no `HY010`/`24000` |
| `SQLPrepare`, rollback, then `SQLExecute` | connected DBC | `SQL_SUCCESS` | — | no re-prepare needed |
| `SQLSetConnectAttr(ACCESS_MODE, 99)` -> `HY024`, then commit | connected DBC | commit `SQL_SUCCESS` | — | `SQLGetDiagRec` returns `SQL_NO_DATA` |
| `SQLSetEnvAttr(unknown)` -> `HY092`, then `SQLEndTran(ENV)` | valid ENV | commit `SQL_SUCCESS` | — | ENV `SQLGetDiagRec` returns `SQL_NO_DATA` |
| `SQLGetFunctions(dbc, 1005, &supported)` | connected | `SQL_SUCCESS` | — | `SQL_TRUE` |
| `SQLGetFunctions(dbc, 999, bitmap)` | connected | `SQL_SUCCESS` | — | bit 1005 set; `set_bits` 56 |
| `SQLGetFunctions(dbc, 0, array)` | connected | `SQL_SUCCESS` | — | `array[23]` (`SQLTransact`) is `SQL_FALSE`; represented ids stay 39 |
| export table | loaded DLL | — | — | `SQLEndTran` present; `SQLTransact` absent |

Shipped-path sentinel: with the shipped autocommit-only sidecar, no path
returns `SQL_SUCCESS_WITH_INFO`, `SQL_STILL_EXECUTING`, `SQL_NO_DATA`, or
`SQL_NEED_DATA`; `SQLEndTran` returns only `SQL_SUCCESS`, `SQL_ERROR`, and
`SQL_INVALID_HANDLE`.

### Forwarding outcomes (ADR 0036)

Setup: the mock in transaction mode (`MOCK_SIDECAR_TRANSACTIONS=1`), the host
advertising `HelloRequest.supports_transactions = 17`, a connected DBC with
`SQL_ATTR_AUTOCOMMIT = SQL_AUTOCOMMIT_OFF` (the mirror is OFF), and an open
transaction (a successful execute). "Diagnostic" is the first
`SQLGetDiagRec` record on the named handle.

| Call | Condition | Return | SQLSTATE | Effect |
|---|---|---|---|---|
| `SQLEndTran(DBC, dbc, SQL_COMMIT)` | manual commit, capable, transaction open | `SQL_SUCCESS` | — | `end_tran` commit sent; transaction cleared; DBC diagnostics cleared |
| `SQLEndTran(DBC, dbc, SQL_ROLLBACK)` | manual commit, capable, transaction open | `SQL_SUCCESS` | — | `end_tran` rollback sent; transaction cleared |
| `SQLEndTran(DBC, dbc, SQL_COMMIT)` | manual commit, capable, no transaction open | `SQL_SUCCESS` | — | `end_tran` commit sent; sidecar answers `SUCCESS` (no-op) |
| `SQLEndTran(DBC, dbc, SQL_COMMIT)` | autocommit ON, capable | `SQL_SUCCESS` | — | no wire; DBC diagnostics cleared |
| `SQLEndTran(DBC, dbc, SQL_COMMIT)` | sidecar without bit 23 | `SQL_SUCCESS` | — | no wire; shipped no-op |
| `SQLEndTran(DBC, dbc, SQL_COMMIT)` | sidecar bit 23 without bit 19 | `SQL_SUCCESS` | — | forwarded; `SQL_TXN_CAPABLE` reports `SQL_TC_NONE` fallback |
| `SQLEndTran(DBC, dbc, 2 or -1)` | manual commit, capable | `SQL_ERROR` | `HY012` | no request; DBC diagnostic |
| `SQLEndTran(DBC, dbc, SQL_COMMIT)` | a statement on the DBC is in `SQL_NEED_DATA` | `SQL_ERROR` | `HY010` | no request; DBC diagnostic (shipped and forward paths) |
| `SQLEndTran(DBC, dbc, SQL_COMMIT)` | sidecar failure reply `40001`/`HYC00` | `SQL_ERROR` | sidecar | DBC diagnostic and diagnostics |
| `SQLEndTran(DBC, dbc, SQL_COMMIT)` | `NO_DATA`, non-operation, malformed | `SQL_ERROR` | `HY000` | session usable |
| `SQLEndTran(DBC, dbc, SQL_COMMIT)` | connection timeout expires | `SQL_ERROR` | `HYT01` | session usable |
| `SQLEndTran(DBC, dbc, SQL_COMMIT)` | cancelled via `SQLCancelHandle(dbc)` | `SQL_ERROR` | `HY008` | transaction outcome unknown; mirror unchanged |
| `SQLEndTran(DBC, dbc, SQL_COMMIT)` | transport failure | `SQL_ERROR` | `08007` | sidecar shut down; outcome unknown |
| `SQLEndTran(DBC, dbc, SQL_COMMIT)` | mirror Unknown (after a timed-out set) | `SQL_SUCCESS` | — | `end_tran` forwarded (conservative routing) |
| `SQLEndTran(ENV, env, SQL_COMMIT)` | two manual-commit capable DBCs, one autocommit ON, one unconnected | `SQL_SUCCESS` | — | two `end_tran` requests in ascending handle-id order; skipped connections untouched |
| `SQLEndTran(ENV, env, SQL_COMMIT)` | two eligible DBCs; first fails `40001`, second succeeds | `SQL_ERROR` | `40001` on ENV | first DBC keeps its `40001`; second committed; fan-out continued |
| `SQLEndTran(ENV, env, SQL_COMMIT)` | eligible DBC in `SQL_NEED_DATA` and another eligible DBC | `SQL_ERROR` | `HY010` on ENV and that DBC | no request for the need-data DBC; fan-out continued |
| `SQLEndTran(ENV, env, SQL_ROLLBACK)` | two eligible DBCs; first times out | `SQL_ERROR` | `HYT01` on ENV | first DBC also `HYT01`; fan-out stopped; second untouched (recorded deviation) |
| `SQLEndTran(ENV, env, SQL_COMMIT)` | two eligible DBCs on different sessions; first transport-fails | `SQL_ERROR` | `08007` on ENV and first DBC | first session's later DBCs skipped with `08007`; other session's DBC committed |
| `SQLEndTran(ENV, env, SQL_COMMIT)` | one eligible DBC warns, none fails | `SQL_SUCCESS_WITH_INFO` | first warning on ENV | DBC keeps its warning |
| `SQLEndTran(ENV, env, SQL_COMMIT)` | no eligible DBC (empty, config-failed, or all autocommit ON) | `SQL_SUCCESS` | — | no request; ENV diagnostics cleared |
| `SQLSetConnectAttr(AUTOCOMMIT, OFF)` | capable sidecar | `SQL_SUCCESS` | — | sidecar stores OFF; getter returns OFF; mirror Off |
| `SQLSetConnectAttr(AUTOCOMMIT, OFF)` | sidecar without bit 23 | `SQL_ERROR` | `HYC00` | no request; mirror and pre-connect record unchanged; getter returns ON |
| `SQLSetConnectAttr(AUTOCOMMIT, OFF)` | capable sidecar, request times out or is cancelled | `SQL_ERROR` | `HYT01` / `HY008` | mirror becomes Unknown; later `SQLEndTran` forwards |
| `SQLSetConnectAttr(AUTOCOMMIT, ON)` | manual commit, transaction open | `SQL_SUCCESS` | — | sidecar commits and switches to ON; getter returns ON; mirror On |
| `SQLSetConnectAttr(AUTOCOMMIT, 7)` | capable sidecar | `SQL_ERROR` | `HY024` | mirror unchanged |
| `SQLSetConnectAttr(TXN_ISOLATION, ...)` | transaction open | `SQL_ERROR` | `HY011` | stored isolation unchanged |
| `SQLDisconnect(dbc)` | manual commit, capable, incomplete transaction | `SQL_ERROR` | `25000` | connection, statements, descriptors, transaction, and mirror kept (Off or Unknown); observing path blocks on the data slot |
| `SQLEndTran(DBC, dbc, SQL_COMMIT)` then `SQLDisconnect(dbc)` | after the `25000` reply | `SQL_SUCCESS` then `SQL_SUCCESS` | — | transaction committed; connection closed; mirror reset On |
| `SQLDisconnect(dbc)` | manual commit, capable, no transaction open | `SQL_SUCCESS` | — | local teardown; mirror reset On |
| `SQLDisconnect(dbc)` | other sidecar failure reply | `SQL_SUCCESS_WITH_INFO` | `01002` | local teardown (existing rule) |
| `SQLDisconnect(dbc)` | connection timeout expires | `SQL_ERROR` | `HYT01` | connection active for retry |
| `SQLGetInfo(dbc, SQL_TXN_CAPABLE)` | transaction mode | `SQL_SUCCESS` | — | 1 (`SQL_TC_DML`), or the `MOCK_SIDECAR_TXN_CAPABLE` override |
| `SQLGetInfo(dbc, SQL_SQL_CONFORMANCE)` | any DBC, before or after connect | `SQL_SUCCESS` | — | 1 (`SQL_SC_SQL92_ENTRY`) |
| `SQLGetInfo(dbc, SQL_DEFAULT_TXN_ISOLATION / SQL_TXN_ISOLATION_OPTION)` | transaction mode | `SQL_SUCCESS` | — | 0 (documented deviation; Slice 3) |
| cursor execute/fetch then forwarded commit | manual commit, capable | `SQL_SUCCESS` | — | cursor position, page, `SQLRowCount`, prepared state, bindings unchanged |

## Replay plan

- `DriverApi` methods needed: **none**. `SQLEndTran` is not a captured replay
  call; `test-harness/src/lib.rs`,
  `test-harness/src/function_baseline_replay.rs`, `SUPPORTED_CALLS`, and
  `KNOWN_CALLS` are unchanged. The shipped path is host-local; the ADR 0036
  forwarding path is exercised by the ABI test, unit tests, and
  `test-harness/tests/connection_attributes.rs` against the mock.
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). The
  `replayable_scenarios_are_the_expected_set` list is unchanged.
- `PENDING_REPLAY` entries this spec adds or removes: **none**.
- Per-scenario outcome: 21 of the 22 shipped rows are green in the ABI test now
  and none is pending; the `HY010` `SQL_NEED_DATA` step in
  `end_tran_need_data_hy010` is added by Slice 1. The
  three `dm` rows are exercised by the direct-FFI test but do not enter the
  captured replay set. The 27 forwarding rows are the follow-up task's
  contract and are added to the ABI test or unit tests there.
- Assertions: direct `assert_eq!` in the ABI test for return codes and values;
  `diagnostic_state` for `08003`, `HY012`, `HY092`, and `HY010`, and for the
  forwarding SQLSTATEs (`HYC00`, `HY011`, `25000`, `HYT01`, `HY000`, `HY008`,
  `08007`, and sidecar-supplied states). No `step_matches` changes.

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
  (line 152) and add it to `exported_entrypoints_are_supported`. Leave
  `SQL_API_SQLTRANSACT = 23` `false`.
- `test-harness/tests/connection_get_functions.rs`: `set_bits` 55 -> 56; the
  comment "82 exported symbols over 53 supported ids" -> "83 exported symbols
  over 54 supported ids"; add 1005 to the supported-id checks. **`represented`
  stays 39** (see Conflicts).
- `sdk/abi-tests/tests/connect.rs`: add `EndTranFn`, the `SQL_API_SQLENDTRAN`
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
  bullet (the tester does not edit `.claude/`; the lane uses an
  operator-applied draft if it cannot write `.claude/`): the shipped
  autocommit-only contract (connected DBC commit/rollback `SQL_SUCCESS`, ENV
  scope always `SQL_SUCCESS`, unconnected or disconnected DBC `08003`, bad
  `CompletionType` `HY012`, bad `HandleType` `HY092`, cursor/prepared state
  preserved), the cursor-behavior `SQLGetInfo` values returning
  `SQL_CB_PRESERVE` (not `HYC00`), and the ADR 0036 capability-gated forward
  path and `25000` disconnect rule when the follow-up lands.
- **Slice 1 (`end-tran-forwarding`) surface expectations:** no new exported
  symbols and no `SQLGetFunctions` change; the proto/server/host/mock/sample
  changes are listed in ADR 0036 §7. The follow-up tester extends this spec's
  forwarding rows and the ABI test before implementation.

## Test plan

### `sdk/abi-tests/tests/connect.rs::end_tran_through_the_dll`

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
2. **Config-failed ENV.** With `DriverConfigFixture::unusable()`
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

No unit test is required beyond the `functions.rs` supported-list update for
the shipped behavior; the shipped path is host-local and fully exercised
through the DLL.

### Forwarding test plan (ADR 0036; follow-up task `end-tran-forwarding`)

- **Unit tests** (`sdk/src/sidecar.rs`, `sdk/src/odbc/attributes.rs`,
  `sdk/src/odbc/handles/`, `sdk/src/odbc/ffi/connection.rs`,
  `sdk/src/odbc/response.rs`): capability copy (bit 23 execution alone, bit 19
  reporting); the local `HYC00` gate for `SQL_AUTOCOMMIT_OFF` (connected,
  pre-connect, and connect-replay); tri-state mirror update on successful
  set/replay, unchanged on rejection, Unknown on timeout/cancel/transport/
  malformed, reset on teardown and `restore_connections_on`; the `HY010`
  `SQL_NEED_DATA` gate on both layers; DBC routing and the dedicated reply
  mapping (success, warning, failure, `NO_DATA`, malformed, unexpected body,
  timeout, cancel `HY008`, transport `08007`); ENV fan-out order, skip set,
  `HY010`/failure/cancel continue-on-failure, timeout stop, per-session
  transport stop, aggregate warning/error precedence, ENV/DBC diagnostics;
  disconnect observing path (blocking/HYT01), `25000` keeps state, other
  failure `01002`, timeout `HYT01`.
- **ABI test** (`sdk/abi-tests/tests/connect.rs`): add a transaction-mode
  section under the mock with `MOCK_SIDECAR_TRANSACTIONS=1` covering the
  forwarding scenario rows above, including `SQLSetConnectAttr(AUTOCOMMIT,
  OFF/ON/7)`, `SQLGetConnectAttr`, `SQLEndTran` commit/rollback, the
  `SQL_NEED_DATA` `HY010` gate, ENV fan-out with a failure fixture,
  `SQLDisconnect` `25000`, and the capability-absent fallback. Keep the 15
  shipped steps (plus the new `HY010` step) unchanged otherwise.
- **Mock tests** (`test-harness/src/bin/mock_sidecar/mod.rs`): hello
  `supports_transactions` with/without the host request bit, `request_name`
  `"end_tran"`, unimplemented-function mapping, attribute policy in and out of
  transaction mode, `in_transaction` transitions, `end_tran` fixtures (shared
  `MOCK_SIDECAR_SQLSTATE`/`MESSAGE`, `hang-end-tran`, `NO_DATA`, `UNEXPECTED`),
  and `disconnect` `25000`.
- **Harness tests** (`test-harness/tests/connection_attributes.rs`): the
  transaction-mode attribute and `SQLEndTran` behavior through the DLL;
  `test-harness/tests/server_operation_enum.rs` updates its governed copy and
  counts (36/25/11); the cross-implementation tier runs the mock and any
  advertising sample.
- **Proto/server tests**: `Operation::EndTran` classification and context,
  request/reply round-trip, and the exhaustive `HelloResponse`/`HelloRequest`
  literals.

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
- **Cursor behavior is driver-defined.** `SQLGetInfo` returns the host-owned
  `SQL_CB_PRESERVE` for `SQL_CURSOR_COMMIT_BEHAVIOR` and
  `SQL_CURSOR_ROLLBACK_BEHAVIOR` (`sdk/src/odbc/info.rs:229`; earlier drafts of
  this spec said `HYC00`, which is stale). The host picks the preserve behavior
  (no effect). A transaction-capable sidecar must preserve its open cursor
  snapshots and prepared statements across `end_tran`. No capture exists and
  none is needed.
- **Shared environments are not represented.** The reference's shared-
  environment `HY092` note cannot be tested because every host ENV handle is
  unshared. No path returns `HY092` for a shared environment.
- **Diagnostics location is a host choice.** The reference does not say where
  a driver-visible `HY092`/`HY012` diagnostic lands. This spec pins the
  resolved token's own handle and no diagnostic for `SQL_INVALID_HANDLE`. For
  forwarded ENV scope the first failure is also posted on the ENV and each
  failed DBC keeps its own diagnostic (reference: application can call
  `SQLGetDiagRec` per connection).
- **`SQL_COMMIT_AND_ROLLBACK` does not exist.** The reference's
  `CompletionType` accepts only `SQL_COMMIT` (0) and `SQL_ROLLBACK` (1); the
  repository defines only those two. Any other value is `HY012`; the wire enum
  has only commit and rollback. The task brief's mention of
  `SQL_COMMIT_AND_ROLLBACK` is not an ODBC value.
- **Not produced by the host (documented, not tested):** `25S01`, `25S02`,
  `25S03`, `40001`, `40002`, `HY001`, `HY013`, `HY115`, `HY117`, `IM001`,
  `IM017`, `IM018`. On the shipped path there is no transaction, no async
  execution, no suspend state, and no timeout, so the shipped path returns only
  `SQL_SUCCESS`, `SQL_ERROR`, and `SQL_INVALID_HANDLE`. On the ADR 0036 forward
  path the host can synthesize `HY000` (unexpected/malformed reply), `HYT01`
  (connection timeout), `HY008` (cancel of the forwarded connection-scoped
  request), `08007` (transport failure; the reference's DBC-scope row for an
  outcome-unknown transaction), and `HY010` (the `SQL_NEED_DATA` gate on both
  paths); the remaining SQLSTATEs are sidecar-supplied and passed through (for
  example `HYC00` for a backend that cannot roll back, or `40001`/`40002`, or a
  sidecar-supplied `25S01`/`25S02`/`25S03`). The host synthesizes no
  `25S01`–`25S03` (no global transaction or two-phase commit). `HY012` and
  `HY092` stay host-enforced before any request. `01000` can be posted from a
  `SUCCESS_WITH_INFO` reply (default warning SQLSTATE). The `HYT00`/`HYT01`
  reference conflict is resolved to `HYT01` (function-specific row).
- **`SQL_TXN_CAPABLE` is no longer `HYC00`.** ADR 0027 forwards InfoType 46
  when the sidecar advertises `supports_txn_capable = 19`, with the
  `SQL_TC_NONE` fallback when absent. ADR 0036 adds the execution bit 23:
  `transaction_capable` is bit 23 alone; a transaction-capable sidecar answers
  1–4 and the host reports it; an autocommit-only sidecar answers
  `SQL_TC_NONE` or withholds bit 19. A bit-23-without-bit-19 sidecar is
  execution-capable but reports the `SQL_TC_NONE` fallback; a bit-19-without-
  bit-23 sidecar reports 1–4 while `SQLEndTran` no-ops and `SQL_AUTOCOMMIT_OFF`
  is refused locally.
- **`SQL_SQL_CONFORMANCE` stays `SQL_SC_SQL92_ENTRY`.** With a
  transaction-capable sidecar the `SQL_TXN_CAPABLE` SQL-92 sentence ("a SQL-92
  conformant driver will never return `SQL_TC_NONE`") is satisfied; the
  SQL-92 Entry requirements for InfoTypes 72 and 26 remain unmet until Slice 3.
  With an autocommit-only sidecar the pre-existing `SQL_SC_SQL92_ENTRY` +
  `SQL_TC_NONE` deviation stands; the reference defines no "no conformance"
  constant, so the host does not return 0.
- **Isolation InfoTypes 26/72 are deferred (ADR 0036 Slice 3).**
  `SQL_DEFAULT_TXN_ISOLATION` (26) and `SQL_TXN_ISOLATION_OPTION` (72) are
  connection-required reference defaults (0), not host-owned, and require an
  open connection (`08003` before connect); they stay 0 even for a
  transaction-capable sidecar. The reference's SQL-92 Entry requirement that
  72 include `SQL_TXN_SERIALIZABLE` and that 26 name a supported level is a
  recorded deviation; with 72 = 0 the reference's "valid values for *ValuePtr*
  can be determined by calling **SQLGetInfo** with *SQL_TXN_ISOLATION_OPTIONS*"
  has no discoverable value. `SQL_ATTR_TXN_ISOLATION` stays sidecar-owned
  forwarded. A defined isolation level the backend cannot support is `HYC00`
  (optional feature not implemented); an out-of-set value is `HY024`. The mock
  already answers `HY024` for an out-of-set value and `HYC00` for the three
  defined unsupported levels; Slice 3 aligns InfoType 72 discovery with the
  accepted set. The mock transaction mode answers `HY011` for a change with an
  open transaction.
- **ENV fan-out stops on a per-connection timeout (recorded deviation).** The
  reference says the driver "will attempt to commit or roll back transactions
  ... on all connections that are in a connected state on that environment."
  The host stops the fan-out on the first per-connection `HYT01` (the
  connection timeout applies per request; continuing would multiply the
  latency), posts `HYT01` on that DBC and the ENV, and leaves the remaining
  connections untouched. A transport failure (`08007`) stops only the failed
  session's remaining connections (each receives `08007` without a request);
  other sessions continue. `HY010`, failure replies, malformed replies, and
  `HY008` per-connection failures continue the fan-out.
- **Suspended state does not apply.** The host advertises
  `SQL_DRIVER_ODBC_VER` `"03.50"`, below the reference's 3.8 threshold, so the
  suspended-state condition ("The driver is ODBC version 3.8, or later") never
  holds; no asynchronous mode exists either. `HY117` is never produced. The
  shipped path sends no request so cancel cannot affect it; the forward path
  can return `HY008`.
- **`SQL_SUCCESS_WITH_INFO` and `SQL_STILL_EXECUTING`.** The shipped path
  never returns them. The forward path can return `SQL_SUCCESS_WITH_INFO` (a
  sidecar warning, or a DBC warning aggregated on ENV scope); no asynchronous
  mode exists, so `SQL_STILL_EXECUTING` is never returned.
- **`SQLDisconnect` observing path is blocking.** For a manual-commit-capable
  connection (`SQLDisconnect` with the mirror `Off`/`Unknown`) the host sends
  `disconnect` on the connection-scoped request path to observe `25000`; it can
  wait behind another connection's in-flight data request on the environment's
  data slot and return `HYT01` where the notification path would defer and
  return `SQL_SUCCESS`. That cost is accepted.
- **No SQL Server capture.** `test-data/expected/`, `REQUIRED_SCENARIOS`,
  `tools/sqlserver-baseline/`, and the golden replay set are unchanged.
  `docs/deferred.md` gets no entry: there is no reference/capture deviation
  (the isolation-InfoType deviation is recorded in the ADR and its follow-up
  task).
