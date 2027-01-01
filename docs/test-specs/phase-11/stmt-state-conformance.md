# Statement state-machine conformance (Phase 11, host-only)

Plan task: `11-stmt-state-conformance`. Follow-up to `11-stmt-state`; fixes the
fourteen divergences recorded there as out of scope.

This is a **host-only conformance fixture**, not a SQL Server capture. There is
no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, and
no `PENDING_REPLAY` entry. This follow-up records the resolved
`SQLDescribeParam` timeout decision in `docs/archive/deferred/` (the architect edits
`docs/archive/deferred/`). Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, `sdk/`, `proto/`,
`samples/`, or `scripts/` changes. The tester changes this spec,
`test-harness/tests/stmt_state_conformance.rs`, and
`test-harness/tests/ipc_deadline.rs`; the coder implements the host fixes and
updates the `sdk/` unit tests.

## Reference digest

Fetched once from the Microsoft ODBC 3.5 Programmer's Reference
(`https://learn.microsoft.com/en-us/sql/odbc/reference/`), `view=sql-server-ver17`.
Quotes are verbatim.

### Appendix B — ODBC State Transition Tables

- **SQLGetDiagField / SQLGetDiagRec** (statement handle): in S1, S2-S3, and
  S8-S10, "SQLGetDiagField always returns an error in this state when
  DiagIdentifier is SQL_DIAG_ROW_COUNT." In S4-S7 it returns success.
- **SQLMoreResults**: S5-S7 -> S1 [nf], [np], and [4] (current result is the
  last result) or S3 [nf], [p] and [4]; S4 -> S1 [nf], [np], and [4] or S2
  [nf], [p], and [4]. S1 and S2-S3 always return `SQL_NO_DATA`.
- **SQLCancel**: S8-S10 -> S1 [1] (`SQLExecDirect` returned `SQL_NEED_DATA`),
  S2 [nr] and [2] / S3 [r] and [2] (`SQLExecute` returned `SQL_NEED_DATA`).
- **SQLParamData**: S9 -> `HY010`; S8 -> S9 [d]; S10 -> execute.
- **SQLFreeStmt**: S8-S10 -> `HY010` for all options; `SQL_DROP` maps to
  `SQLFreeHandle`.
- **SQLDisconnect**: S8-S10 -> (`HY010`).
- **SQLGetStmtAttr**: S8-S10 -> `HY010`; S5-S7 `ROW_NUMBER`: S6 -> --[1] or
  ([v] and [2]) `24000` [b] and [2] `HY109` [i] and [2]; S7 -> -- [i] or
  ([v] and [2]) `24000` [b] and [2] `HY109`[1] and [2].
- **SQLSetPos**: S8-S10 -> `HY010`; S5 -> `24000`; S6/S7 -> -- [s] S8 [d]
  S11 [x] `24000` [b] `HY109` [i].
- **SQLFetch / SQLFetchScroll**: S8-S10 -> `HY010`; S6/S7 mixing -> `HY010`.
- **SQLGetTypeInfo and the catalog functions**: S8-S10 -> `HY010`; S2-S3 ->
  S1 [e] S5 [s] S11 [x]; S4 -> S1 [e] and [1] S5 [s] and [1] S11 [x] and [1]
  `24000`[2].
- **SQLDescribeParam**: S8-S10 -> `HY010`; S1 -> `HY010`; S4/S5-S7 -> `HY010`.
- **SQLNumParams, SQLNumResultCols, SQLDescribeCol, SQLColAttribute,
  SQLRowCount, SQLBindCol, SQLGetCursorName, SQLSetCursorName, SQLGetDescField,
  SQLGetDescRec, SQLSetDescField, SQLSetDescRec, SQLCopyDesc**: S8-S10 ->
  `HY010`.

### SQLGetDiagField

- `RecNumber`: "If the DiagIdentifier argument indicates any field of the
  diagnostics header, RecNumber is ignored. If not, it should be more than 0."
- `SQL_DIAG_ROW_COUNT`: "The number of rows affected by an insert, delete, or
  update performed by SQLExecute, SQLExecDirect, SQLBulkOperations, or
  SQLSetPos. It is driver-defined after a cursor specification has been
  executed. The contents of this field are defined only for statement handles.
  Calling SQLGetDiagField with a DiagIdentifier of SQL_DIAG_ROW_COUNT on other
  than a statement handle will return SQL_ERROR. The data in this field is also
  returned in the RowCountPtr argument of SQLRowCount. The data in this field
  is reset after every nondiagnostic function call, whereas the row count
  returned by SQLRowCount remains the same until the statement is set back to
  the prepared or allocated state."
- `SQL_ERROR`: "The DiagIdentifier argument was SQL_DIAG_CURSOR_ROW_COUNT,
  SQL_DIAG_DYNAMIC_FUNCTION, SQL_DIAG_DYNAMIC_FUNCTION_CODE, or
  SQL_DIAG_ROW_COUNT, but Handle was not a statement handle."
- Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
  `SQL_INVALID_HANDLE`, `SQL_NO_DATA`.

### SQLGetStmtAttr

- `SQL_ATTR_ROW_NUMBER` `24000`: "The argument Attribute was
  SQL_ATTR_ROW_NUMBER and the cursor was not open, or the cursor was positioned
  before the start of the result set or after the end of the result set."
- `SQL_ATTR_ROW_NUMBER` `HY109`: "The Attribute argument was
  SQL_ATTR_ROW_NUMBER and the row had been deleted or could not be fetched."
- `HY010`: "(DM) SQLExecute, SQLExecDirect, SQLBulkOperations, or SQLSetPos was
  called for the StatementHandle and returned SQL_NEED_DATA. This function was
  called before data was sent for all data-at-execution parameters or columns."
- Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
  `SQL_INVALID_HANDLE`.

### SQLSetPos

- `RowNumber`: "Position of the row in the rowset on which to perform the
  operation specified with the *Operation* argument. If *RowNumber* is 0, the
  operation applies to every row in the rowset."
- "The *RowNumber* argument specifies the number of the row in the rowset on
  which to perform the operation specified by the *Operation* argument. If
  *RowNumber* is 0, the operation applies to every row in the rowset.
  *RowNumber* must be a value from 0 to the number of rows in the rowset."
- "In the C language, arrays are 0-based and the *RowNumber* argument is
  1-based. For example, to update the fifth row of the rowset, an application
  modifies the rowset buffers at array index 4 but specifies a *RowNumber* of
  5."
- "All operations position the cursor on the row specified by RowNumber."
- `SQL_POSITION`: "The driver positions the cursor on the row specified by
  RowNumber. The contents of the row status array pointed to by the
  SQL_ATTR_ROW_OPERATION_PTR statement attribute are ignored for the
  SQL_POSITION Operation."
- `SQL_REFRESH`: "The driver positions the cursor on the row specified by
  *RowNumber* and refreshes data in the rowset buffers for that row."
- `HY109`: "The Operation argument was SQL_UPDATE, SQL_DELETE, or SQL_REFRESH,
  and the row identified by the RowNumber argument had been deleted or had not
  been fetched. (DM) The RowNumber argument was 0, and the Operation argument
  was SQL_POSITION."
- `HY010`: "(DM) SQLExecute, SQLExecDirect, SQLBulkOperations, or SQLSetPos was
  called for the StatementHandle and returned SQL_NEED_DATA. This function was
  called before data was sent for all data-at-execution parameters or columns."
- `HYT00`: "The query timeout period expired before the data source returned
  the requested result set." `HYT01`: "The connection timeout period expired
  before the data source responded to the request."
- Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_NEED_DATA`,
  `SQL_STILL_EXECUTING`, `SQL_ERROR`, `SQL_INVALID_HANDLE`.

### SQLMoreResults

- "If all results have been processed, SQLMoreResults returns SQL_NO_DATA."
- "Calling SQLCloseCursor, or SQLFreeStmt with an Option of SQL_CLOSE,
  discards all the result sets and row counts that were available as a result
  of the execution of the batch. The statement handle returns to either the
  allocated or prepared state."
- `HY010`: "(DM) SQLExecute, SQLExecDirect, SQLBulkOperations, or SQLSetPos was
  called for the StatementHandle and returned SQL_NEED_DATA. This function was
  called before data was sent for all data-at-execution parameters or columns."
- Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
  `SQL_INVALID_HANDLE`, `SQL_NO_DATA`.

### SQLParamData

- `HY010`: "(DM) The previous function call was not a call to SQLExecDirect,
  SQLExecute, SQLBulkOperations, or SQLSetPos where the return code was
  SQL_NEED_DATA, or the previous function call was a call to SQLPutData. The
  previous function call was a call to SQLParamData."
- `HY010`: "SQLExecute, SQLExecDirect, SQLBulkOperations, or SQLSetPos was
  called for the StatementHandle and returned SQL_NEED_DATA. SQLCancel was
  called before data was sent for all data-at-execution parameters or columns."
- Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
  `SQL_INVALID_HANDLE`, `SQL_NEED_DATA`.

### SQLCancel

- "After SQLExecute or SQLExecDirect returns SQL_NEED_DATA and before data has
  been sent for all data-at-execution parameters, an application can call
  SQLCancel to cancel the statement execution. After the statement has been
  canceled, the application can call SQLExecute or SQLExecDirect again."
- "In ODBC 3.5, a call to SQLCancel when no processing is being done on the
  statement is not treated as SQLFreeStmt with the SQL_CLOSE option, but has is
  no effect at all."
- Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
  `SQL_INVALID_HANDLE`.

### SQLFreeStmt

- `HY010`: "(DM) SQLExecute, SQLExecDirect, SQLBulkOperations, or SQLSetPos was
  called for the StatementHandle and returned SQL_NEED_DATA. This function was
  called before data was sent for all data-at-execution parameters or columns."
- `SQL_DROP`: "This option is deprecated. A call to SQLFreeStmt with an Option
  of SQL_DROP is mapped in the Driver Manager to SQLFreeHandle."
- Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
  `SQL_INVALID_HANDLE`.

### SQLDisconnect

- `HY010`: "(DM) SQLExecute, SQLExecDirect, SQLBulkOperations, or SQLSetPos was
  called for a StatementHandle associated with the ConnectionHandle and
  returned SQL_NEED_DATA. This function was called before data was sent for all
  data-at-execution parameters or columns."
- Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
  `SQL_INVALID_HANDLE`.

### SQLFetch

- `HY010`: "(DM) SQLFetch was called for the StatementHandle after
  SQLExtendedFetch was called and before SQLFreeStmt with the SQL_CLOSE option
  was called."
- "Calls to SQLFetch can be mixed with calls to SQLFetchScroll but cannot be
  mixed with calls to SQLExtendedFetch."
- Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_NO_DATA`, `SQL_ERROR`,
  `SQL_INVALID_HANDLE`.

### SQLExtendedFetch

- `HY010`: "(DM) SQLExtendedFetch was called for the StatementHandle after
  SQLFetch or SQLFetchScroll was called and before SQLFreeStmt was called with
  the SQL_CLOSE option. (DM) SQLBulkOperations was called for a statement
  before SQLFetch, SQLFetchScroll, or SQLExtendedFetch was called, and then
  SQLExtendedFetch was called before SQLFreeStmt was called with the SQL_CLOSE
  option."
- "Calls to SQLExtendedFetch cannot be mixed with calls to SQLFetch or
  SQLFetchScroll, and if SQLBulkOperations is called before any fetch function
  is called, SQLExtendedFetch cannot be called until the cursor is closed and
  reopened. That is, SQLExtendedFetch can be called only in statement state
  S7."
- Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_NO_DATA`,
  `SQL_STILL_EXECUTING`, `SQL_ERROR`, `SQL_INVALID_HANDLE`.

### SQLGetTypeInfo

- `HY010`: "(DM) SQLExecute, SQLExecDirect, SQLBulkOperations, or SQLSetPos was
  called for the StatementHandle and returned SQL_NEED_DATA. This function was
  called before data was sent for all data-at-execution parameters or columns."
- `HY004`: "The DataType argument was neither a valid SQL data type nor a
  driver-specific data type." `24000`: "A cursor was open on the
  StatementHandle." `HYT00`: query timeout. `HYT01`: connection timeout.
- Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
  `SQL_INVALID_HANDLE`.

### SQLDescribeParam

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.

SQLSTATE rows:

| SQLSTATE | Error | Description |
| --- | --- | --- |
| HY010 | Function sequence error | (DM) The function was called before calling **SQLPrepare** or **SQLExecDirect** for the *StatementHandle*. ... (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |

The page lists no `HYT00` row; `HYT01` is its only timeout SQLSTATE, tied to
`SQL_ATTR_CONNECTION_TIMEOUT`.

### SQLTables and the catalog functions

- `HY010`: "(DM) SQLExecute, SQLExecDirect, SQLBulkOperations, or SQLSetPos was
  called for the StatementHandle and returned SQL_NEED_DATA. This function was
  called before data was sent for all data-at-execution parameters or columns."
- `HYT00`: query timeout. `HYT01`: connection timeout.
- Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
  `SQL_INVALID_HANDLE`.

### SQLCopyDesc

- `HY010`: "(DM) The descriptor handle in SourceDescHandle or TargetDescHandle
  was associated with a StatementHandle for which SQLExecute, SQLExecDirect,
  SQLBulkOperations, or SQLSetPos was called and returned SQL_NEED_DATA. This
  function was called before data was sent for all data-at-execution parameters
  or columns."
- `HY007`: "A statement associated with SourceDescHandle was not prepared or
  executed." `HY016`: "The TargetDescHandle argument was associated with an
  IRD." `HY021`: "The descriptor information was not consistent."
- Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
  `SQL_INVALID_HANDLE`.

## Scope

In scope (fourteen host conformance fixes):

1. **Need-data gate coverage.** While a statement is in `SQL_NEED_DATA`, every
   entrypoint that would start a new operation or change state returns
   `SQL_ERROR`/`HY010` after the handle/connection gates and before any request
   or state change: `SQLSetPos`, `SQLMoreResults`, `SQLNumResultCols`,
   `SQLDescribeCol(W)`, `SQLColAttribute(W)`, `SQLRowCount`, `SQLNumParams`,
   `SQLDescribeParam`, `SQLBindCol`, `SQLGetCursorName(W)`,
   `SQLSetCursorName(W)`, `SQLFreeStmt`, `SQLGetStmtAttr(W)`,
   `SQLGetTypeInfo(W)`, the catalog functions, `SQLGetDescField/Rec(W)`,
   `SQLSetDescField/Rec`, and `SQLCopyDesc`.
2. **`SQLFreeStmt(SQL_DROP)` and `SQLDisconnect` in need-data** return `HY010`
   instead of freeing/tearing down; the handle/connection stays valid.
3. **`SQLParamData` twice in a row (S9)** returns `HY010` instead of advancing
   to the next parameter or executing.
4. **`SQLCancel` in need-data after `SQLExecDirect`** restores S1 (Allocated),
   not a prior prepared state.
5. **`SQLMoreResults` `NO_DATA`** leaves S1/S2 (Allocated or Prepared), not
   Executed with the previous row count; a repeated call stays `SQL_NO_DATA`.
6. **`SQL_DIAG_ROW_COUNT` (identifier 3)** is implemented: statement handle
   only, `SQLLEN`, same value as `SQLRowCount` until reset, reset to 0 after
   every nondiagnostic function call; header field (ignores `RecNumber`).
7. **`release_cursor` on a fatal transport failure** does not drop the
   buffered result without `close_cursor` (keeps the cursor so a retry can
   release it).
8. **A failed fetch still sets the fetch family.** Once `SQLFetch`/
   `SQLFetchScroll` or `SQLExtendedFetch` has been called on a cursor, the
   other family is `SQL_ERROR`/`HY010` until `SQLFreeStmt(SQL_CLOSE)`, even
   when the first call failed; `SQLFreeStmt(SQL_CLOSE)` clears the family so
   the other family can proceed.
9. **`SQLParamData` validates before taking the state out** (a rejected call
   must not mutate the need-data state).
10. **`SQLGetStmtAttr(ROW_NUMBER)` in S7 with an invalid row** (deleted or
    unfetchable) returns `HY109`, not `24000`; no cursor / before start /
    after end stays `24000`.
11. **Catalog functions use `SQL_ATTR_QUERY_TIMEOUT` (`HYT00`), not
    `SQL_ATTR_CONNECTION_TIMEOUT`; `SQLDescribeParam` uses the DBC
    `SQL_ATTR_CONNECTION_TIMEOUT` (`HYT01`), not `SQL_ATTR_QUERY_TIMEOUT`;
    `SQLGetInfo` stays on `connection_timeout` (`HYT01`).**
12. **`SQLGetTypeInfo` uses `begin_catalog_call`** (the catalog-call state reset
    including the IRD clear) instead of duplicating `reset_execution` +
    `clear_prepared`.
13. **`SQLGetDiagField` header fields ignore `rec_number`**; verify against the
    reference and pin the behavior.
14. **`SQLSetPos` `SQL_POSITION` keeps the rowset start.** `SQL_POSITION`
    positions the cursor on the row within the current rowset and does not
    move the rowset start; `RowNumber` is the row in the current rowset, so a
    later `SQL_REFRESH` with `RowNumber` 1 targets the rowset's first row
    (absolute row 1), not the positioned row.

Out of scope:

- No driver implementation in this fixture; the coder implements the fixes.
- No `ScenarioDefinition`, `REQUIRED_SCENARIOS`, baseline JSON, or
  `PENDING_REPLAY` change; the resolved `SQLDescribeParam` decision is recorded
  in `docs/archive/deferred/` by the architect.
- No change to `tools/sqlserver-baseline/`, `test-data/expected/`, `sdk/`,
  `proto/`, `samples/`, or `scripts/`.
- No new dependencies.

## Target layout

- `test-harness/tests/stmt_state_conformance.rs`: one test per divergence
  (fourteen tests), using the mock sidecar and the existing harness helpers.
  Scenario 1 also associates an explicit descriptor as the statement's ARD and
  pins the explicit-descriptor need-data gate on the descriptor handle;
  scenario 6 also pins the `SQL_DIAG_ROW_COUNT` reset after a descriptor call
  on an implicit descriptor. Scenario 11 is
  `catalog_uses_query_timeout_and_describe_param_uses_connection_timeout`:
  `SQLTables` expires with `HYT00` under `SQL_ATTR_QUERY_TIMEOUT` (connection
  timeout 30); `SQLDescribeParam` succeeds when only `SQL_ATTR_QUERY_TIMEOUT`
  is 1 (connection timeout 30) and expires with `HYT01` under
  `SQL_ATTR_CONNECTION_TIMEOUT` 1 (query timeout 30).
- `test-harness/tests/ipc_deadline.rs`: revise
  `connection_timeout_catalog_reports_hyt01_on_the_statement` to
  `query_timeout_catalog_reports_hyt00_on_the_statement`, expecting `HYT00`
  under `SQL_ATTR_QUERY_TIMEOUT`; replace
  `query_timeout_describe_param_reports_hyt00_on_the_statement` with
  `connection_timeout_describe_param_reports_hyt01_on_the_statement`, setting
  `SQL_ATTR_CONNECTION_TIMEOUT` 1 and `SQL_ATTR_QUERY_TIMEOUT` 30 and
  expecting `SQL_ERROR`/`HYT01` on the statement; keep
  `connection_timeout_info_reports_hyt01_on_the_connection` on
  `SQL_ATTR_CONNECTION_TIMEOUT`.
- Existing tests that already pin a behavior stay unchanged unless the new
  contract supersedes them (none do; the new tests add the missing cases).

## Invariants

- The ODBC reference decides behavior and SQLSTATEs; the mock sidecar is the
  oracle only where the reference is silent or explicitly driver-defined.
- Every gated call runs after the handle/connection gates and before any
  request or state change; the mock report proves no request was sent.
- A rejected call leaves the statement/connection state unchanged.
- No new dependencies.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings
cargo test -q -p flex-odbc-test-harness --test stmt_state_conformance -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test ipc_deadline -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
.\scripts\gate.ps1
```

All must be green after implementation. The new tests are red on the current
tree.

## Test contract

`test-harness/tests/stmt_state_conformance.rs` is the executable form of this
spec. Each test is one scenario; the expected-outcomes table below is the
contract.

| Scenario | Divergence | Expected outcome |
| --- | --- | --- |
| `need_data_gates_every_statement_entrypoint` | 1 | Every listed entrypoint returns `SQL_ERROR`/`HY010` in need-data; an explicit descriptor associated as the ARD gates `SQLGetDescField` with `HY010` on the descriptor handle; no request is sent; the sequence still completes |
| `free_stmt_drop_and_disconnect_are_gated_in_need_data` | 2 | `SQLFreeStmt(SQL_DROP)` and `SQLDisconnect` return `SQL_ERROR`/`HY010`; the handle/connection stays valid; no `free_stmt`/`disconnect` request |
| `param_data_twice_in_a_row_is_hy010` | 3 | A second `SQLParamData` in S9 returns `SQL_ERROR`/`HY010`; the sequence still completes |
| `cancel_in_need_data_after_exec_direct_restores_allocated` | 4 | `SQLCancel` after `SQLExecDirect` need-data restores S1; `SQLExecute`/`SQLNumParams`/`SQLNumResultCols` are `HY010`; cancel after `SQLExecute` need-data restores S2/S3 |
| `more_results_no_data_leaves_allocated_or_prepared` | 5 | After `SQL_NO_DATA`, `SQLRowCount`/`SQLNumResultCols`/`SQLFetch` are `HY010`; a repeated `SQLMoreResults` stays `SQL_NO_DATA`; a prepared batch is re-executable |
| `diag_row_count_is_a_statement_header_field` | 6 | `SQL_DIAG_ROW_COUNT` returns the `SQLRowCount` value in S4/S5, ignores `RecNumber`/`BufferLength`, is `SQL_ERROR` on non-statement handles and in S1/S2/S3/S8-S10, and resets to 0 after a nondiagnostic call, including a descriptor call on an implicit descriptor |
| `fatal_release_failure_keeps_the_buffered_cursor` | 7 | After a fatal `free_cursor` failure, `SQLFetch` still returns the buffered row and a retry `SQLCloseCursor` is `08S01`, not `24000` |
| `failed_fetch_still_sets_the_fetch_family` | 8 | After a failed `SQLFetch`, `SQLExtendedFetch` is `SQL_ERROR`/`HY010`; after a failed `SQLExtendedFetch`, `SQLFetch` is `SQL_ERROR`/`HY010`; `SQLFreeStmt(SQL_CLOSE)` clears the family so a re-executed cursor can use the other family |
| `param_data_validation_does_not_mutate_need_data` | 9 | A rejected `SQLParamData` (conversion error `22018`) leaves the need-data state intact; a repeated call is still `22018`, not `HY010` |
| `row_number_in_s7_invalid_row_is_hy109` | 10 | A deleted or unfetchable row in S7 returns `HY109`; no cursor / before start / after end stays `24000` |
| `catalog_uses_query_timeout_and_describe_param_uses_connection_timeout` | 11 | `SQLTables` expires with `HYT00` under `SQL_ATTR_QUERY_TIMEOUT` (connection timeout 30); `SQLDescribeParam` succeeds with query timeout 1 / connection timeout 30 (not governed by `SQL_ATTR_QUERY_TIMEOUT`) and expires with `HYT01` under `SQL_ATTR_CONNECTION_TIMEOUT` 1 (query timeout 30); `SQLGetInfo` stays `HYT01` under `SQL_ATTR_CONNECTION_TIMEOUT` in `ipc_deadline.rs` |
| `get_type_info_resets_the_catalog_state` | 12 | `SQLGetTypeInfo` replaces the prepared/executed state and IRD; `SQLExecute` is `HY010`; the 19-column catalog is installed |
| `diag_header_fields_ignore_rec_number` | 13 | `SQL_DIAG_NUMBER`, `SQL_DIAG_RETURNCODE`, `SQL_DIAG_CURSOR_ROW_COUNT`, and `SQL_DIAG_ROW_COUNT` ignore `RecNumber`; `SQL_DIAG_CURSOR_ROW_COUNT`/`SQL_DIAG_ROW_COUNT` on non-statement handles are `SQL_ERROR` |
| `set_pos_position_keeps_the_rowset_start` | 14 | After `SQL_POSITION` on row 2 of a 3-row rowset, `SQL_ATTR_ROW_NUMBER` is 2; `SQL_REFRESH` with `RowNumber` 1 refreshes absolute row 1 (the rowset's first row) and `SQL_ATTR_ROW_NUMBER` becomes 1; `SQL_REFRESH` with `RowNumber` 2 refreshes absolute row 2 and `SQL_ATTR_ROW_NUMBER` becomes 2 |

Scenario 11 waits out the mock's 2 s bounded hold after each timed-out call and
uses a fresh environment for the `SQLDescribeParam` phase, because the mock
fixes its mode per process and keeps the data slot until the timed-out handler
returns.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: every scenario is host-only tooling (`replay: none`,
  `portability: host`). All run in their own test binary against the mock
  sidecar; no SQL Server capture, no baseline JSON, no deviation entry in
  `docs/archive/deferred.md`.
- The existing unit, ABI, SDK conformance, and golden suites in the acceptance
  commands are the regression oracle and must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `need_data_gates_every_statement_entrypoint` | host-only tooling | red: missing gates return success or send requests | **green** |
| `free_stmt_drop_and_disconnect_are_gated_in_need_data` | host-only tooling | red: `SQL_DROP` frees the handle and `SQLDisconnect` tears down | **green** |
| `param_data_twice_in_a_row_is_hy010` | host-only tooling | red: the second call advances/executes | **green** |
| `cancel_in_need_data_after_exec_direct_restores_allocated` | host-only tooling | red: cancel restores the prior prepared state | **green** |
| `more_results_no_data_leaves_allocated_or_prepared` | host-only tooling | red: state stays Executed with the previous row count | **green** |
| `diag_row_count_is_a_statement_header_field` | host-only tooling | red: `SQL_DIAG_ROW_COUNT` is unimplemented | **green** |
| `fatal_release_failure_keeps_the_buffered_cursor` | host-only tooling | red: the fatal failure drops the cursor | **green** |
| `failed_fetch_still_sets_the_fetch_family` | host-only tooling | red: a failed fetch clears `fetch_mode` to `None` | **green** |
| `param_data_validation_does_not_mutate_need_data` | host-only tooling | red: the rejected call takes the state out | **green** |
| `row_number_in_s7_invalid_row_is_hy109` | host-only tooling | red: returns `SQL_SUCCESS`/1 instead of `HY109` | **green** |
| `catalog_uses_query_timeout_and_describe_param_uses_connection_timeout` | host-only tooling | red: `SQLDescribeParam` is governed by `SQL_ATTR_QUERY_TIMEOUT` and reports `HYT00`, not `SQL_ATTR_CONNECTION_TIMEOUT`/`HYT01` | **green** |
| `get_type_info_resets_the_catalog_state` | host-only tooling | red: the need-data gate is missing; the state reset is pinned | **green** |
| `diag_header_fields_ignore_rec_number` | host-only tooling | red: `SQL_DIAG_ROW_COUNT` is treated as a record field | **green** |
| `set_pos_position_keeps_the_rowset_start` | host-only tooling | red: `SQL_POSITION` moves `RowsetPosition`, so `SQL_REFRESH` with `RowNumber` 1 refreshes absolute row 2 | **green** |

## Conflicts / pending

- **`wire-protocol.md` wording (divergence 11).** `.claude/rules/wire-protocol.md`
  says "`SQL_ATTR_CONNECTION_TIMEOUT` for catalog and information calls". The
  ODBC reference gives catalog functions `HYT00` (query timeout) and `HYT01`
  (connection timeout); catalog functions use `SQL_ATTR_QUERY_TIMEOUT`, while
  `SQLDescribeParam` and `SQLGetInfo` stay on `SQL_ATTR_CONNECTION_TIMEOUT`.
  The rule's wording should be updated to "`SQLDescribeParam` and information
  calls"; the host behavior follows the reference.
- **`SQLDescribeParam` timeout SQLSTATE — resolved.** The reference page lists
  `HYT01` (connection timeout, tied to `SQLSetConnectAttr`,
  `SQL_ATTR_CONNECTION_TIMEOUT`) for `SQLDescribeParam` and does not list
  `HYT00`. ADR 0007 and the frozen phase-7 deadline table
  (`docs/test-specs/phase-7/grpc-only-slice2-deadlines.md`) already assign
  describe requests to `SQL_ATTR_CONNECTION_TIMEOUT`/`HYT01`. The architect
  decision resolves `DEF-2026-12-19-sql-describe-param-timeout-sqlstate`:
  `SQLDescribeParam` uses the DBC `SQL_ATTR_CONNECTION_TIMEOUT` deadline and
  reports `HYT01` on expiry. Catalog functions keep
  `SQL_ATTR_QUERY_TIMEOUT`/`HYT00` (their reference pages list `HYT00`);
  `SQLGetInfo` stays on connection timeout/`HYT01`. The architect records the
  decision in `docs/archive/deferred/`.
- **`SQLGetDiagField` header fields (divergence 13).** The reference says
  header fields ignore `RecNumber` and that `SQL_DIAG_ROW_COUNT` and
  `SQL_DIAG_CURSOR_ROW_COUNT` on a non-statement handle are `SQL_ERROR`. The
  current code already ignores `RecNumber` for `SQL_DIAG_NUMBER`,
  `SQL_DIAG_RETURNCODE`, and `SQL_DIAG_CURSOR_ROW_COUNT`, and returns
  `SQL_ERROR` for `SQL_DIAG_CURSOR_ROW_COUNT` on a non-statement handle. The
  deviation is `SQL_DIAG_ROW_COUNT`: it is unimplemented and falls into the
  record-field branch. No reference/capture conflict; the test pins the
  reference behavior.
- **`SQLGetTypeInfo` IRD clear (divergence 12).** `Ird::materialize` clears the
  records before extending them, so the missing `ird.clear_records()` in
  `SQLGetTypeInfo` is not observable on the normal success path. The test pins
  the catalog-call state reset (prepared/executed state cleared, 19-column IRD
  installed, `SQLExecute` `HY010`); the need-data gate for `SQLGetTypeInfo` is
  the red assertion.
- **`SQLSetPos` and `SQLRowCount` need-data gate (divergence 1).** On the
  current tree these already return `HY010` in a valid need-data sequence
  because the prior state is Prepared/Allocated and `is_executed()` is false.
  The test still pins `HY010` and the no-request rule; the red assertions are
  the other entrypoints.
- **`SQLGetDiagField` `SQL_DIAG_ROW_COUNT` in S1/S2/S3/S8-S10.** Appendix B says
  `SQLGetDiagField` "always returns an error in this state when DiagIdentifier
  is SQL_DIAG_ROW_COUNT"; the test pins `SQL_ERROR` there and `SQL_SUCCESS` in
  S4/S5.
- **`SQLSetPos(SQL_POSITION)` and `RowsetPosition` (divergence 14) — resolved.**
  The reference defines `RowNumber` as the row in the current rowset and
  `SQL_POSITION` positions the cursor within the rowset without moving it.
  Scenario 14 now pins the reference behavior: `SQL_POSITION` on row 2 leaves
  the rowset start at row 1, so `SQL_REFRESH` with `RowNumber` 1 refreshes
  absolute row 1. The earlier task-goal deviation
  (`DEF-2026-12-19-sqlsetpos-position-moves-the-rowset`) is closed by the
  coder.
- **`SQLSetConnectAttr` need-data gate.** The reference's `SQLSetConnectAttr`
  `HY010` covers a statement on the connection in `SQL_NEED_DATA`; the task's
  14 divergences did not list this entrypoint. Recorded as a follow-up in
  `docs/archive/deferred/open.md` (`DEF-2026-12-19-sqlsetconnectattr-need-data-gate`).
