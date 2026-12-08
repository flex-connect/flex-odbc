# SQLRowCount (Phase 1)

This spec covers `SQLRowCount`, the fourth Phase 1 metadata function (ADR 0003
section 6, Sequencing step 2). It reports the row count cached by the last
execute. The earlier fixture pinned the SELECT/non-query paths (`-1`), the
zero-row SELECT (`0`), and the handle-state errors. This fixture adds the
searched-DML counts: `UPDATE`, `INSERT`, and `DELETE` report their
affected-row count, a zero-row DML is `SQL_NO_DATA` with a cached count of `0`,
and `SET NOCOUNT ON` makes the count unavailable (`-1`). The behavior is
captured from `odbc32.dll` (the Windows Driver Manager) against the SQL Server
driver (`SQLSRV32.DLL` 10.00.26100, DBMS 16.00.4245).

The fixture appends seven scenarios to the end of the `Metadata` domain list
(after `row_count_null_handle`), regenerates
`test-data/expected/function-baselines.json` (790 scenarios), and records a
`PENDING_REPLAY` entry for each scenario whose affected-row path does not exist
yet. No flex-odbc implementation exists for the DML counts; every outcome below
is the captured SQL Server / Driver Manager behavior.

`SQLRowCount` takes only a handle and a numeric output pointer, so it has no
wide (`SQL...W`) form and no ANSI/wide entrypoint split.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlrowcount-function?view=sql-server-ver17
- [Determining the Number of Affected Rows](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/determining-the-number-of-affected-rows?view=sql-server-ver17)
- Related: [SQLExecDirect](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17),
  [SQLExecute](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecute-function?view=sql-server-ver17),
  [SQLCloseCursor](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17),
  [SQLFreeStmt](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreestmt-function?view=sql-server-ver17),
  [SQLDisconnect](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldisconnect-function?view=sql-server-ver17)

Signature:

```c
SQLRETURN SQLRowCount(
     SQLHSTMT   StatementHandle,
     SQLLEN *   RowCountPtr);
```

## Reference digest

Verbatim from the page above. Do not paraphrase.

### Arguments

*StatementHandle* [Input] Statement handle.

*RowCountPtr* [Output] Points to a buffer in which to return a row count. For
**UPDATE**, **INSERT**, and **DELETE** statements, for the SQL_ADD,
SQL_UPDATE_BY_BOOKMARK, and SQL_DELETE_BY_BOOKMARK operations in
**SQLBulkOperations**, and for the SQL_UPDATE or SQL_DELETE operations in
**SQLSetPos**, the value returned in \**RowCountPtr* is either the number of
rows affected by the request or -1 if the number of affected rows is not
available.

When **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, **SQLSetPos, or
SQLMoreResults** is called, the SQL_DIAG_ROW_COUNT field of the diagnostic data
structure is set to the row count, and the row count is cached in an
implementation-dependent way. **SQLRowCount** returns the cached row count
value. The cached row count value is valid until the statement handle is set
back to the prepared or allocated state, the statement is reexecuted, or
**SQLCloseCursor** is called. Note that if a function has been called since the
SQL_DIAG_ROW_COUNT field was set, the value returned by **SQLRowCount** might
be different from the value in the SQL_DIAG_ROW_COUNT field because the
SQL_DIAG_ROW_COUNT field is reset to 0 by any function call.

For other statements and functions, the driver may define the value returned
in \**RowCountPtr*. For example, some data sources may be able to return the
number of rows returned by a **SELECT** statement or a catalog function before
fetching the rows.

Many data sources cannot return the number of rows in a result set before
fetching them; for maximum interoperability, applications should not rely on
this behavior.

### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLSTATE

When **SQLRowCount** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an associated
SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType*
of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The following table
lists the SQLSTATE values commonly returned by **SQLRowCount** and explains
each one in the context of this function; the notation "(DM)" precedes the
descriptions of SQLSTATEs returned by the Driver Manager. The return code
associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the \*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLRowCount** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) The function was called prior to calling **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** for the *StatementHandle*. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

### Comments

If the last SQL statement executed on the statement handle was not an
**UPDATE**, **INSERT**, or **DELETE** statement or if the *Operation* argument
in the previous call to **SQLBulkOperations** was not SQL_ADD,
SQL_UPDATE_BY_BOOKMARK, or SQL_DELETE_BY_BOOKMARK, or if the *Operation*
argument in the previous call to **SQLSetPos** was not SQL_UPDATE or
SQL_DELETE, the value of \**RowCountPtr* is driver-defined.

## Wire contract: `OperationResponse.affected_rows`

This task adds one additive field to `OperationResponse` (the coder's change,
not the tester's):

```proto
optional uint64 affected_rows = 9;  // rows affected by a searched DML; absent otherwise
```

The host contract:

- `SUCCESS` or `SUCCESS_WITH_INFO` with `affected_rows` present: the host
  caches that value as the `SQLRowCount` value; a `SUCCESS_WITH_INFO` reply
  posts its warning SQLSTATE normally.
- `NO_DATA` (a zero-row `INSERT`/`UPDATE`/`DELETE`): `SQLExecDirect` returns
  `SQL_NO_DATA` with no diagnostic. The host caches `affected_rows` when the
  field is present, otherwise `0`. The capture confirms `SQLRowCount` returns
  `SQL_SUCCESS`/`0` after `SQL_NO_DATA`.
- A reply without `affected_rows` keeps the existing page-based rule: `0` for
  an empty initial page, `-1` for a non-empty SELECT or a non-query, and the
  prepared non-query stays `0`. This keeps protocol-v1 sidecars working and is
  also the `SET NOCOUNT ON` path (captured `-1`).
- An `affected_rows` value above `SQLLEN`'s range is a malformed reply:
  `SQL_ERROR`/`HY000`, like a malformed page.

## Semantics from the reference

- For `UPDATE`, `INSERT`, and `DELETE` statements, for the
  `SQL_ADD`/`SQL_UPDATE_BY_BOOKMARK`/`SQL_DELETE_BY_BOOKMARK` operations of
  `SQLBulkOperations`, and for the `SQL_UPDATE`/`SQL_DELETE` operations of
  `SQLSetPos`, the value is the number of affected rows or `-1` when that number
  is not available.
- `SQLExecute`, `SQLExecDirect`, `SQLBulkOperations`, `SQLSetPos`, and
  `SQLMoreResults` set `SQL_DIAG_ROW_COUNT` and cache the row count.
  `SQLRowCount` returns the cached value. The cache is valid until the
  statement is returned to the prepared or allocated state, the statement is
  re-executed, or `SQLCloseCursor` is called. A later function call may reset
  `SQL_DIAG_ROW_COUNT` to 0 without changing the value `SQLRowCount` returns.
- **For any other statement or function the value is driver-defined.** This is
  the clause that governs the SELECT and non-query paths.
- Returns `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`, or
  `SQL_INVALID_HANDLE`.
- Diagnostics: `01000`, `HY000`, `HY001`, `HY010`, `HY013`, `HY117`, `HYT01`,
  `IM001`. The `HY010` row is the reachable one: the function was called before
  `SQLExecute`, `SQLExecDirect`, `SQLBulkOperations`, or `SQLSetPos`, or an
  asynchronous operation was still running. Async, canceled, timed-out,
  suspended-transaction, memory, and unsupported-function paths do not exist in
  this host slice, so none of the other states is reachable.
- The reference gives no behavior for a null `RowCountPtr`; it is an
  application error (see "Conflicts / pending").

## Scenarios

All scenarios are Phase 1 and are matched only on their `role: "assert"` steps.
Setup steps (`alloc_env`, `set_env_attr`, `alloc_dbc`, `connect`, `alloc_stmt`,
and the DDL/DML state-reproduction calls) are skipped by the matcher; the SQL
Server `connect` warning records are not asserted. The seven new scenarios are
appended after `row_count_null_handle`, the end of the `Metadata` domain list.

Existing (Phase 0a / earlier Phase 1 fixture):

- `row_count_for_select` (flex / portable) — execute
  `select customer_id, name from customers order by customer_id`, then ask for
  the row count; proves `SQL_SUCCESS` with `-1`.
- `row_count_before_execute` (flex / portable) — allocate a statement and never
  execute it; proves `SQL_ERROR`/`HY010`.
- `row_count_after_close_cursor` (flex / portable) — execute a one-column
  select, `SQLCloseCursor`, then ask for the row count; proves `SQL_ERROR`/
  `HY010`.
- `row_count_after_free_stmt_close` (flex / portable) — the same sequence with
  `SQLFreeStmt(SQL_CLOSE)`; proves the option behaves like `SQLCloseCursor` for
  the count.
- `row_count_after_failed_execute` (flex / portable) — execute a nonexistent
  table (whose text also contains the mock sidecar's `FAIL` marker), then ask
  for the row count; proves a failed execute leaves the statement unexecuted,
  so the call is `SQL_ERROR`/`HY010`.
- `row_count_after_non_query` (flex / portable) — execute `set nocount on`
  (a successful non-DML statement), then ask for the row count; the captured
  value is `-1`.
- `row_count_empty_result_set` (flex / portable) — execute
  `select customer_id from customers where 1 = 0` (zero rows), then ask for the
  row count; proves the call succeeds and reports 0.
- `row_count_after_disconnect` (flex / portable) — execute a one-column select,
  `SQLDisconnect`, then ask for the row count; D1 invalidation makes the call
  `SQL_INVALID_HANDLE`.
- `row_count_null_handle` (flex / dm) — `SQLRowCount(NULL, ...)`; the Driver
  Manager returns `SQL_INVALID_HANDLE`. Reference-only, never replayed.

Added by this fixture:

- `row_count_after_update` (flex / portable) — execute a value-preserving
  searched UPDATE that matches two rows; proves `SQL_SUCCESS` and `SQLRowCount`
  `2`.
- `row_count_after_insert` (flex / portable) — create a connection-scoped
  `#temp` table in setup, insert one row, then ask for the count; proves
  `SQL_SUCCESS` and `SQLRowCount` `1`.
- `row_count_after_delete` (flex / portable) — create the `#temp` table and
  insert two rows in setup, delete both, then ask for the count; proves
  `SQL_SUCCESS` and `SQLRowCount` `2`.
- `row_count_after_zero_row_update` (flex / portable) — create the `#temp`
  table in setup, then execute a searched UPDATE that matches no rows; proves
  `SQLExecDirect` is `SQL_NO_DATA` with no SQLSTATE and `SQLRowCount` is
  `SQL_SUCCESS`/`0`.
- `row_count_after_zero_row_delete` (flex / portable) — the same sequence with
  a searched DELETE; proves `SQL_NO_DATA` with no SQLSTATE and
  `SQLRowCount`/`0`.
- `row_count_after_execute_update` (flex / portable) — prepare the searched
  UPDATE, execute it, then ask for the count; proves `SQLExecute` caches the
  affected-row count and `SQLRowCount` reports `2`.
- `row_count_after_update_nocount` (flex / portable) — `set nocount on` in
  setup, then execute the searched UPDATE and ask for the count; proves the
  count is unavailable (`-1`) when the server suppresses it. NOCOUNT is
  connection-scoped and this scenario has its own connection.

A prepared-but-not-executed statement is not a separate scenario: the reference
requires an execute before `SQLRowCount`, so the prepared state is the same
`HY010` as the never-executed state. A null `RowCountPtr` is not captured
because the reference defines no behavior for it; see "Conflicts / pending".

## Exact SQL text of the new steps

Recorded in the capture and required from the mock sidecar and the three CSV
samples so replay reproduces the same server-visible behavior:

- `update customers set name = name where customer_id <= 2` — the
  value-preserving searched UPDATE (two affected rows).
- `create table #row_count_temp (id int not null, name varchar(20) null)` —
  setup DDL; a local (`#`) temp table is connection-scoped and is dropped when
  the scenario's connection is freed.
- `insert into #row_count_temp (id, name) values (1, 'a')` — the one-row INSERT.
- `insert into #row_count_temp (id, name) values (1, 'a'), (2, 'b')` — the
  two-row setup INSERT.
- `delete from #row_count_temp where id <= 2` — the two-row DELETE.
- `update #row_count_temp set name = name where id = 99` — the zero-row UPDATE
  (`SQL_NO_DATA`).
- `delete from #row_count_temp where id = 99` — the zero-row DELETE
  (`SQL_NO_DATA`).
- `set nocount on` — the setup non-query that makes a later affected-row count
  unavailable.

The UPDATE self-assignment leaves every persistent `customers`/`orders` value
unchanged, and the INSERT/DELETE touch only the connection-scoped temp table, so
the persistent fixture and the query tier are unaffected. Each new scenario was
captured twice and produced an identical record. See "Capture status" for why
the checked-in baseline was regenerated with the tool's merge mode rather than
one monolithic run.

## Expected outcomes

From `test-data/expected/function-baselines.json`. `—` means no SQLSTATE and no
`result`; `-1`/`0`/`1`/`2` is the captured `result.rowCount`.

| Scenario | Step id | Call | Return | SQLSTATE | RowCount | Match |
|---|---|---|---|---|---|---|
| `row_count_for_select` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id, name ...")` | `SQL_SUCCESS` | — | — | return |
| `row_count_for_select` | `row_count` | `SQLRowCount(stmt)` | `SQL_SUCCESS` | — | -1 | return, result |
| `row_count_before_execute` | `row_count` | `SQLRowCount(stmt)` on a never-executed statement | `SQL_ERROR` | `HY010` | — | return, sql_state |
| `row_count_after_close_cursor` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id ...")` | `SQL_SUCCESS` | — | — | return |
| `row_count_after_close_cursor` | `close_cursor` | `SQLCloseCursor(stmt)` | `SQL_SUCCESS` | — | — | return |
| `row_count_after_close_cursor` | `row_count` | `SQLRowCount(stmt)` after close | `SQL_ERROR` | `HY010` | — | return, sql_state |
| `row_count_after_free_stmt_close` | `exec_direct` | same select | `SQL_SUCCESS` | — | — | return |
| `row_count_after_free_stmt_close` | `free_stmt_SQL_CLOSE` | `SQLFreeStmt(stmt, SQL_CLOSE)` | `SQL_SUCCESS` | — | — | return |
| `row_count_after_free_stmt_close` | `row_count` | `SQLRowCount(stmt)` after close | `SQL_ERROR` | `HY010` | — | return, sql_state |
| `row_count_after_failed_execute` | `exec_direct` | `SQLExecDirect(stmt, "select * from missing_table /* FAIL */")` | `SQL_ERROR` | `42S02` (recorded, not matched) | — | return |
| `row_count_after_failed_execute` | `row_count` | `SQLRowCount(stmt)` after the failure | `SQL_ERROR` | `HY010` | — | return, sql_state |
| `row_count_after_non_query` | `exec_direct` | `SQLExecDirect(stmt, "set nocount on")` | `SQL_SUCCESS` | — | — | return |
| `row_count_after_non_query` | `row_count` | `SQLRowCount(stmt)` | `SQL_SUCCESS` | — | -1 | return, result |
| `row_count_empty_result_set` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id from customers where 1 = 0")` | `SQL_SUCCESS` | — | — | return |
| `row_count_empty_result_set` | `row_count` | `SQLRowCount(stmt)` | `SQL_SUCCESS` | — | 0 | return, result |
| `row_count_after_disconnect` | `exec_direct` | one-column select | `SQL_SUCCESS` | — | — | return |
| `row_count_after_disconnect` | `disconnect` | `SQLDisconnect(dbc)` | `SQL_SUCCESS` | — (null) | — | return, sql_state |
| `row_count_after_disconnect` | `row_count` | `SQLRowCount(stmt)` after disconnect | `SQL_INVALID_HANDLE` | — (null) | — | return, sql_state |
| `row_count_null_handle` | `row_count` | `SQLRowCount(NULL, ...)` | `SQL_INVALID_HANDLE` | — | — | return |
| `row_count_after_update` | `exec_direct` | `SQLExecDirect(stmt, "update customers set name = name where customer_id <= 2")` | `SQL_SUCCESS` | — | — | return |
| `row_count_after_update` | `row_count` | `SQLRowCount(stmt)` | `SQL_SUCCESS` | — | 2 | return, result |
| `row_count_after_insert` | `exec_direct_2` | `SQLExecDirect(stmt, "insert into #row_count_temp (id, name) values (1, 'a')")` | `SQL_SUCCESS` | — | — | return |
| `row_count_after_insert` | `row_count` | `SQLRowCount(stmt)` | `SQL_SUCCESS` | — | 1 | return, result |
| `row_count_after_delete` | `exec_direct_3` | `SQLExecDirect(stmt, "delete from #row_count_temp where id <= 2")` | `SQL_SUCCESS` | — | — | return |
| `row_count_after_delete` | `row_count` | `SQLRowCount(stmt)` | `SQL_SUCCESS` | — | 2 | return, result |
| `row_count_after_zero_row_update` | `exec_direct_2` | `SQLExecDirect(stmt, "update #row_count_temp set name = name where id = 99")` | `SQL_NO_DATA` | — (null) | — | return, sql_state |
| `row_count_after_zero_row_update` | `row_count` | `SQLRowCount(stmt)` | `SQL_SUCCESS` | — | 0 | return, result |
| `row_count_after_zero_row_delete` | `exec_direct_2` | `SQLExecDirect(stmt, "delete from #row_count_temp where id = 99")` | `SQL_NO_DATA` | — (null) | — | return, sql_state |
| `row_count_after_zero_row_delete` | `row_count` | `SQLRowCount(stmt)` | `SQL_SUCCESS` | — | 0 | return, result |
| `row_count_after_execute_update` | `prepare` | `SQLPrepare(stmt, "update customers set name = name where customer_id <= 2")` | `SQL_SUCCESS` | — | — | return |
| `row_count_after_execute_update` | `execute` | `SQLExecute(stmt)` | `SQL_SUCCESS` | — (null) | — | return, sql_state |
| `row_count_after_execute_update` | `row_count` | `SQLRowCount(stmt)` | `SQL_SUCCESS` | — | 2 | return, result |
| `row_count_after_update_nocount` | `exec_direct_2` | `SQLExecDirect(stmt, "update customers set name = name where customer_id <= 2")` | `SQL_SUCCESS` | — | — | return |
| `row_count_after_update_nocount` | `row_count` | `SQLRowCount(stmt)` | `SQL_SUCCESS` | — | -1 | return, result |

Captured (unmatched) detail:

- The `HY010` steps carry
  `[Microsoft][ODBC Driver Manager] Function sequence error` with native error
  0. The message is advisory; the matched field is the SQLSTATE.
- The failed-execute step records `42S02` and SQL Server's message; neither is
  matched, because both are server-specific. The SQL text carries the mock
  sidecar's `FAIL` marker so replay reproduces the failed execute.
- `SQL_INVALID_HANDLE` steps record no diagnostics and no SQLSTATE.
  `row_count_after_disconnect` matches `sql_state` and the capture records none,
  so the host must also leave no diagnostic state for the invalid handle.
- The two `SQL_NO_DATA` steps record no SQLSTATE and no message. The capture
  confirms the affected count is still cached and available: `SQLRowCount`
  returns `SQL_SUCCESS`/`0`.
- The `SET NOCOUNT ON` path records an ordinary `SQL_SUCCESS` for the UPDATE but
  `SQLRowCount` returns `SQL_SUCCESS`/`-1`; no diagnostic is posted.
- The seven new records were each captured twice and are byte-identical. The
  checked-in baseline has 790 scenarios (the 783 pre-existing records plus the
  seven appended); the fixture diff is add-only. See "Capture status".

## Capture status

The monolithic `functions --no-load` run with no filter did not complete at the
current 790-scenario catalog size. Three attempts that ran the whole catalog in
one process aborted with exit code 116 at *different* later, unrelated
scenarios (for example `get_type_info_all_types` and
`fetch_scroll_rows_fetched_zero_no_data`) and printed no
`sqlserver-baseline:` managed-exception line, so this is a native fault after
many scenarios rather than a scenario expectation. Each of those scenarios and
each of the seven new scenarios captures successfully alone (and the seven run
together in one process), so the instability is process-accumulation, not the
new SQL. This matches the pre-existing full-capture crash documented for
`copy_desc_stale_target` in
`docs/test-specs/phase-5/sql-special-columns.md`.

The checked-in baseline was therefore regenerated with the tool's documented
merge mode: `functions --no-load --capture <name>` for each of the seven new
scenarios. The tool re-read the checked-in file, captured the seven records
from SQL Server, re-serialized every existing record from the file unchanged,
and inserted the new records in `Catalog` order. `git diff --numstat` on the
baseline shows insertions only; no existing record changed. The remaining 783
records are the previous, already-reviewed capture from the same driver,
database, and data loader.

## Why the row count is `-1` for SELECT, `0` for an empty result, and the affected count for DML

The reference defines the row count for DML and the bulk/positioned operations;
for every other statement the value is driver-defined. A SELECT's row count is
generally unknown before fetching, so SQL Server returns `-1` for the captured
non-empty SELECT and for the successful non-query (`set nocount on`). ADR 0003
section 6 pins that interim behavior: the host does not count the rows a
non-empty SELECT will return and always reports "not available" (`-1`) after a
successful execute. The zero-row SELECT is the boundary the capture surfaced:
SQL Server can know the result is empty and reports `0`.

For a searched DML the reference gives the value its real meaning. The capture
matches it:

- UPDATE affecting two rows: `2`;
- INSERT of one row: `1`;
- DELETE of two rows: `2`;
- UPDATE/DELETE matching no rows: `SQLExecDirect` is `SQL_NO_DATA` and
  `SQLRowCount` is `0` (the count is available and is zero);
- UPDATE with `SET NOCOUNT ON`: `-1` (the number of affected rows is not
  available), exactly the reference's "or -1" fallback.

No reference/capture conflict exists for these paths: the reference's DML
meaning and its `-1` fallback both match SQL Server.

## Success-with-info conformance is mock-driven only

SQL Server does not warn on a searched `UPDATE`/`INSERT`/`DELETE`, so the
capture cannot produce a `SQL_SUCCESS_WITH_INFO` DML step. The spec does not
fabricate one. The host contract still accepts a `SUCCESS_WITH_INFO` reply that
carries `affected_rows`: the warning SQLSTATE is posted normally and the count
is cached. The coder covers that path with a host/sidecar test modeled on the
existing `exec_direct_status_success_with_info` case in
`test-harness/tests/statement_exec_direct.rs`, extended to assert the cached
`affected_rows` value. Reasons: no server warning is available to capture; the
wire contract is the architect's decision; the mock's `exec-success-with-info`
mode already exists.

## Host behavior implied

`SQLRowCount` reads host-local statement state; it sends no request to the
sidecar and holds no object lock across I/O.

- **State gate:** the function succeeds only after a successful execute,
  including `SQLExecDirect` returning `SQL_NO_DATA` for a zero-row DML. The
  statement needs the minimal "last execute succeeded" state that
  `SQLNumResultCols` also requires.
- **Value precedence:** a cached `affected_rows` from the last execute wins.
  Otherwise apply the page-based rule: `0` for an empty initial result page
  (zero-row SELECT), `-1` for a non-empty SELECT or non-query, and `0` for a
  prepared non-query executed by `SQLExecute`. The `SET NOCOUNT ON` DML has no
  `affected_rows`, so it falls to the non-query `-1`.
- **`SQL_NO_DATA`:** `SQLExecDirect` returns `SQL_NO_DATA` with no diagnostic
  and marks the statement executed; `SQLRowCount` then succeeds with the cached
  `affected_rows` (or `0` when absent).
- **Malformed count:** an `affected_rows` value above `SQLLEN`'s range is
  `SQL_ERROR`/`HY000`, like a malformed page.
- **Never executed / failed execute:** `SQLExecDirect` clears the previous
  result before the round trip, so a failed execute leaves the statement
  unexecuted; the call is `SQL_ERROR`/`HY010`.
- **Closed cursor:** `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` discard the
  result set and reset the statement to its initial state, so the call after a
  close is `SQL_ERROR`/`HY010`.
- **Disconnected connection:** the D1 invalidation check runs before the state
  gate and returns `SQL_INVALID_HANDLE`.
- **Null `RowCountPtr`:** the reference defines no behavior; the host guards the
  pointer rather than dereferencing it. No scenario pins it.
- **Error precedence:**
  1. A stale token or a disconnected connection is `SQL_INVALID_HANDLE` (D1),
     checked first.
  2. A statement with no successful execute (never executed, failed execute, or
     a closed cursor) is `SQL_ERROR`/`HY010`.
  3. Otherwise `SQL_SUCCESS` with the cached count (`affected_rows` when
     present; else `0` for an empty initial page, otherwise `-1`).
  The reference's other SQLSTATEs (`HY001`, `HY013`, `HY117`, `HYT01`,
  `IM001`) have no reachable path in this host slice.

## Replay plan

- `DriverApi` methods needed: none new. `row_count(stmt) -> (SQLRETURN,
  SQLLEN)` and the `SQLRowCount` replay arm already exist;
  `test-harness/src/function_baseline_replay.rs::execute_step` already maps the
  call and produces `result = {"rowCount": n}` on success.
- Replay test location and scenario filter: the golden replay in
  `test-harness/tests/function_baseline_replay.rs`
  (`function_baselines_replay_against_the_mock`) drives
  `function_baseline_replay::replay_document` against the mock sidecar; the
  harness CLI runs the same set with `--replay`.
- Mock/sample work for the coder: teach the mock sidecar and the three CSV
  samples the exact DML SQL texts above so `exec_direct`/`execute` return
  `affected_rows` (or `NO_DATA`), with no result/page for a DML. The mock's
  `exec-success-with-info` mode gains an `affected_rows` value for the
  mock-only warning case.
- `PENDING_REPLAY` entries this spec adds: six —
  `row_count_after_update`, `row_count_after_insert`, `row_count_after_delete`,
  `row_count_after_zero_row_update`, `row_count_after_zero_row_delete`, and
  `row_count_after_execute_update`. Each is pending on the `affected_rows`/
  `NO_DATA` implementation and mock DML modeling (task
  `1-sql-row-count-searched-dml`). `row_count_after_update_nocount` is **not**
  pending: it already replays green today (the mock's demo-page fallback yields
  `-1`, the captured NOCOUNT value), so it joins the golden pin now and must
  stay green after the mock models the DML (the mock must reply without
  `affected_rows` for that SQL text).
- Assertions: `step_matches` over the steps above; setup steps are skipped.
  The new scenarios assert the captured `2`/`1`/`2`/`0`/`0`/`2`/`-1` values and
  the `SQL_NO_DATA` return with a null SQLSTATE.
- Fixture-commit totals against the mock over the 790 catalog scenarios:
  650 are flex/portable, of which 602 replay green and 48 are `PENDING_REPLAY`
  (42 pre-existing plus the six added here); the other 140 are excluded by
  policy (131 flex/non-portable and 9 capture-only). 0 failed.
  `row_count_after_update_nocount` is in the golden
  `replayable_scenarios_are_the_expected_set`; the six pending entries are not
  and the golden list is otherwise unchanged.
- Harness run: `cargo test -p flex-odbc-test-harness -- --test-threads=1` —
  every test binary reports `ok`, 0 failed; the two replay integration tests
  (`function_baselines_replay_against_the_mock`,
  `explicit_pending_entries_still_fail_replay`) pass.
- Mock readiness today: the exact DML SQL is unmodeled, so `exec_direct` falls
  through to the synthesized demo result/page and `SQLRowCount` reports `-1`;
  `execute` of the prepared UPDATE is `HY000` ("unknown query"). That is why the
  six scenarios are red and pending until the coder models them.
- When the coder adds `affected_rows` and the mock/sample DML replies, the six
  `PENDING_REPLAY` entries must be removed in the same implementation commit and
  the six scenarios join the golden pin. If any one deviates, do not delete a
  matched field: keep it pending with the deviation reason and record it in
  `docs/deferred.md`.

Per-scenario outcome:

| Scenario | Classification | Outcome |
|---|---|---|
| `row_count_after_update` | flex / portable | `PENDING_REPLAY`: `affected_rows`/mock DML not implemented; green when `SQLRowCount` reports 2. |
| `row_count_after_insert` | flex / portable | `PENDING_REPLAY`: `affected_rows`/mock DML not implemented; green when `SQLRowCount` reports 1. |
| `row_count_after_delete` | flex / portable | `PENDING_REPLAY`: `affected_rows`/mock DML not implemented; green when `SQLRowCount` reports 2. |
| `row_count_after_zero_row_update` | flex / portable | `PENDING_REPLAY`: `NO_DATA`/`affected_rows` not implemented; green when the execute is `SQL_NO_DATA` with no SQLSTATE and the count is 0. |
| `row_count_after_zero_row_delete` | flex / portable | `PENDING_REPLAY`: `NO_DATA`/`affected_rows` not implemented; green when the execute is `SQL_NO_DATA` with no SQLSTATE and the count is 0. |
| `row_count_after_execute_update` | flex / portable | `PENDING_REPLAY`: `SQLExecute` has no prepared-DML `affected_rows` caching yet; green when the execute succeeds and the count is 2. |
| `row_count_after_update_nocount` | flex / portable | golden now: replays green because the reply has no `affected_rows` and the non-query fallback is -1; must stay green after the DML modeling. |

## Conflicts / pending

- **Zero-row SELECT — resolved to follow the capture.** The capture returns `0`
  for `where 1 = 0` while the non-empty SELECT and the non-query return `-1`.
  The host detects an empty initial result page at execute time and caches `0`.
  ADR 0003 section 6 and the roadmap are updated by the architect to match;
  `docs/deferred.md` records the resolution.
- **Null `RowCountPtr` is undefined and omitted.** The reference defines no
  behavior for a null output pointer; no scenario was added and the host guards
  the pointer.
- **Searched-DML counts — captured, implementation pending.** The reference and
  the capture agree (`2`/`1`/`2`, `0` after `SQL_NO_DATA`, `-1` with NOCOUNT).
  The six implementation-dependent scenarios are `PENDING_REPLAY` with the
  reason above; the `docs/deferred.md` "SQLRowCount for searched DML needs the
  response status shape" item is resolved by the `affected_rows` wire contract.
- **Success-with-info is mock-only.** SQL Server does not warn on a searched
  DML, so no DML `SUCCESS_WITH_INFO` step is captured; the coder covers it with
  the extended `exec_direct_status_success_with_info` host/sidecar test.
- **The prepared state is not separately captured.** The reference requires an
  execute before `SQLRowCount`, so prepared-but-not-executed is the same
  `HY010` as never-executed. `SQLExecute`-then-count is covered by
  `row_count_after_execute_update` and the earlier `row_count_after_execute*`
  scenarios.
- **No timeout/cancel test.** `SQLRowCount` reads host-local state and sends
  nothing to the sidecar, so issue #1 and ADR 0002 do not apply.
