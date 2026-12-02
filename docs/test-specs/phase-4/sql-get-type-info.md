# SQLGetTypeInfo (Phase 4)

## Reference

- [SQLGetTypeInfo function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgettypeinfo-function?view=sql-server-ver17)
  — syntax, `DataType`/`SQL_ALL_TYPES`, return codes, diagnostics, the "valid
  but unsupported returns an empty result set" rule, the 19-column result set,
  and the ordering rule.
- [SQLFetch function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17)
  and [SQLGetData function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17)
  — the catalog result set is read like any other cursor.
- `um/sql.h` and `um/sqlext.h` (Windows SDK 10.0.26100.0) — `SQL_ALL_TYPES`
  (0), the `SQL_*` type codes used here (`SQL_DECIMAL` 3, `SQL_INTEGER` 4,
  `SQL_DOUBLE` 8, `SQL_VARCHAR` 12, `SQL_TYPE_TIMESTAMP` 93, `SQL_BIT` -7,
  `SQL_WVARCHAR` -9, `SQL_INTERVAL_YEAR` 101), and the result-set column
  semantics.

ANSI `SQLGetTypeInfo` only. `SQLGetTypeInfoW` is Phase 5 and out of scope.

## Scope of this slice

The host implements **seven basic types** and returns one row for each, in the
reference's `DATA_TYPE` order:

| Type | Code | `SQL_DATA_TYPE` | `SQL_DATETIME_SUB` |
|---|---|---|---|
| `SQL_WVARCHAR` | -9 | -9 | NULL |
| `SQL_BIT` | -7 | -7 | NULL |
| `SQL_DECIMAL` | 3 | 3 | NULL |
| `SQL_INTEGER` | 4 | 4 | NULL |
| `SQL_DOUBLE` | 8 | 8 | NULL |
| `SQL_VARCHAR` | 12 | 12 | NULL |
| `SQL_TYPE_TIMESTAMP` | 93 | 9 (`SQL_DATETIME`) | 3 (`SQL_CODE_TIMESTAMP`) |

No variant, interval, GUID, XML, long, or other driver-specific type is in
scope. `TYPE_NAME`, `COLUMN_SIZE`, `CREATE_PARAMS`, `NULLABLE`, the
searchability/case flags, and the scale fields are host-defined values that
must be consistent with the reference; the coder pins them in the host-only
conformance test.

The **SQL Server capture is the oracle only for the call's shape**: return
codes, sequence rules, and the result-set columns. The captured row values are
the SQL Server driver's full type list and are **not portable**: they describe
SQL Server's types (`int`, `nvarchar`, `datetime`, `sql_variant`, ...), not the
host's seven. The capture's `result` field is recorded for reference and never
matched. The host's seven rows and 19 columns are pinned by a host-only
conformance test (see below).

The reference's result set has **19 columns**; a driver may define additional
columns beyond column 19. The host returns exactly the 19 reference columns
(column names and types below). SQL Server returns a 20th `USERTYPE` column;
that is allowed by the reference and is not a conflict.

### Result-set columns (reference)

| # | Name | Data type | Nullable |
|---|---|---|---|
| 1 | `TYPE_NAME` | `VARCHAR` | not NULL |
| 2 | `DATA_TYPE` | `SMALLINT` | not NULL |
| 3 | `COLUMN_SIZE` | `INTEGER` | yes |
| 4 | `LITERAL_PREFIX` | `VARCHAR` | yes |
| 5 | `LITERAL_SUFFIX` | `VARCHAR` | yes |
| 6 | `CREATE_PARAMS` | `VARCHAR` | yes |
| 7 | `NULLABLE` | `SMALLINT` | not NULL |
| 8 | `CASE_SENSITIVE` | `SMALLINT` | not NULL |
| 9 | `SEARCHABLE` | `SMALLINT` | not NULL |
| 10 | `UNSIGNED_ATTRIBUTE` | `SMALLINT` | yes |
| 11 | `FIXED_PREC_SCALE` | `SMALLINT` | not NULL |
| 12 | `AUTO_UNIQUE_VALUE` | `SMALLINT` | yes |
| 13 | `LOCAL_TYPE_NAME` | `VARCHAR` | yes |
| 14 | `MINIMUM_SCALE` | `SMALLINT` | yes |
| 15 | `MAXIMUM_SCALE` | `SMALLINT` | yes |
| 16 | `SQL_DATA_TYPE` | `SMALLINT` | not NULL |
| 17 | `SQL_DATETIME_SUB` | `SMALLINT` | yes |
| 18 | `NUM_PREC_RADIX` | `INTEGER` | yes |
| 19 | `INTERVAL_PRECISION` | `SMALLINT` | yes |

### Implementation approach (the coder's contract)

`SQLGetTypeInfo` is **host-local**. No `get_type_info` request is added, and no
`proto/`, mock-sidecar, or sample change is needed.

- **Static table.** The host builds the reference's 19-column result set from a
  static basic-type table with exactly seven rows, one per type, in `DATA_TYPE`
  order: `SQL_WVARCHAR` -9, `SQL_BIT` -7, `SQL_DECIMAL` 3, `SQL_INTEGER` 4,
  `SQL_DOUBLE` 8, `SQL_VARCHAR` 12, `SQL_TYPE_TIMESTAMP` 93. `TYPE_NAME`,
  `COLUMN_SIZE`, `CREATE_PARAMS`, the nullability/searchability flags, and the
  scale fields are host-defined values consistent with the reference.
- **Filtering.** `SQL_ALL_TYPES` (0) returns all seven rows; an individual
  supported `DataType` returns that type's row; a valid ODBC type outside the
  seven (for example `SQL_INTERVAL_YEAR` 101) returns an **empty result set**;
  a value that is neither an ODBC data type nor a driver-specific type (for
  example 9999) is `SQL_ERROR`/`HY004`.
- **Install.** The host installs the table as the statement's `Result`/`Page`
  and opens a cursor, exactly as a query result is installed, and **clears any
  prepared state** (captured: `SQLExecute` after a catalog call is `HY010`).
  `SQLFetch`, `SQLGetData`, `SQLNumResultCols`, `SQLDescribeCol`, and
  `SQLColAttribute` then read it like any result set; no IPC is involved.
- **Cursor state.** `SQLGetTypeInfo` opens a result set on the statement. An
  already-open cursor (fetched or not) is `24000`; the capture shows the SQL
  Server driver returns it and does not replace or close the open cursor.

## Scenarios

All scenarios live in
`tools/sqlserver-baseline/Scenarios/TypeInfoScenarios.cs` (`Scenarios.TypeInfo`)
and are appended to `Catalog.All` after `Scenarios.Functions`, keeping the
checked-in JSON insertion-only.

- `get_type_info_all_types` — connected statement, `SQL_ALL_TYPES` (0);
  success with the full catalog result set.
- `get_type_info_integer`, `get_type_info_decimal`, `get_type_info_double`,
  `get_type_info_bit`, `get_type_info_varchar`, `get_type_info_wvarchar`,
  `get_type_info_timestamp` — one call per basic `DataType`; the capture records
  what SQL Server returns for that type.
- `get_type_info_unknown_type` — `SQL_INTERVAL_YEAR` (101), a valid ODBC 3.x
  type the SQL Server driver does not support; the reference says this is an
  empty result set.
- `get_type_info_invalid_type` — `DataType` 9999, which is neither an ODBC data
  type nor a driver-specific type; the reference's `HY004` applies.
- `get_type_info_after_disconnect` — connect, allocate a statement, disconnect,
  then call; `SQLDisconnect` invalidated the statement (D1).
- `get_type_info_null_handle` — `SQLGetTypeInfo(NULL, ...)`; DM-screened.
- `get_type_info_with_open_cursor` — `SQLExecDirect` a SELECT (cursor open, no
  fetch), then call; the reference's `24000` applies.
- `get_type_info_after_prepare` — prepare a SELECT, call, close the catalog
  cursor, then `SQLExecute`; shows the prepared state was cleared.
- `get_type_info_then_metadata` — call, then `SQLNumResultCols` and
  `SQLDescribeCol` on the catalog result; the helper does not consume the cursor
  (`readResult: false`) so the recorded metadata steps read it directly.
- `get_type_info_then_fetch` — call, then `SQLFetch` and `SQLGetData` for
  column 1; the helper does not consume the cursor.

There is deliberately **no before-connect scenario**. A statement handle cannot
exist on an allocated-but-unconnected connection: `SQLAllocHandle(SQL_HANDLE_STMT)`
is `SQL_ERROR`/`08003` (captured by `alloc_stmt_on_allocated_connection`), so
the reference's before-connect `HY010` is unreachable through the API. The
failed allocation plus a null-handle call would only duplicate
`get_type_info_null_handle`, so it is not captured here.

The capture helper (`ScenarioContext.GetTypeInfo`) records the call's `handle`,
numeric `dataType`, `dataTypeName`, and `sqlAllTypes` (for 0). On success it
reads the result set with `SQLNumResultCols`/`SQLDescribeCol`/`SQLFetch`/
`SQLGetData` in the `Run` customize hook, outside the recorded steps, and stores
the column definitions, total `rowCount`, the distinct `dataTypes`, and the
basic-type `rows` in the step's `result`. Those reads are reference-only and are
not steps.

## Expected outcomes

Captured from the SQL Server ODBC driver (`SQLSRV32.DLL` 10.00.26100) through
the Windows Driver Manager. `Match` is the fixture's matcher policy; `result`
is never matched.

| Scenario | `DataType` | Return | SQLSTATE | Match | Classification |
|---|---|---|---|---|---|
| `get_type_info_all_types` | 0 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_type_info_integer` | 4 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_type_info_decimal` | 3 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_type_info_double` | 8 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_type_info_bit` | -7 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_type_info_varchar` | 12 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_type_info_wvarchar` | -9 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_type_info_timestamp` | 93 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_type_info_unknown_type` | 101 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_type_info_invalid_type` | 9999 | `SQL_ERROR` | `HY004` | return, sql_state | flex / portable |
| `get_type_info_after_disconnect` | 0 | `SQL_INVALID_HANDLE` | — | return, sql_state | flex / portable |
| `get_type_info_null_handle` | 0 | `SQL_INVALID_HANDLE` | — | return | flex / dm |
| `get_type_info_with_open_cursor` | 0 | `SQL_ERROR` | `24000` | return, sql_state | flex / portable |
| `get_type_info_after_prepare` | 0 | `SQL_SUCCESS`, then `SQLExecute` `SQL_ERROR` | `HY010` on execute | return; return, sql_state | flex / portable |
| `get_type_info_then_metadata` | 0 | `SQL_SUCCESS` (all metadata calls) | — | return | flex / portable |
| `get_type_info_then_fetch` | 0 | `SQL_SUCCESS` (fetch/get-data) | — | return | flex / portable |

Captured values recorded for reference only (never matched):

| Scenario | Captured result |
|---|---|
| `get_type_info_all_types` | 20 columns (SQL Server's 19 + `USERTYPE`), 37 rows, DATA_TYPEs `-150,-11,-10,-9,-8,-7,-6,-5,-4,-3,-2,-1,1,2,3,4,5,6,7,12,93`; 16 basic-type rows |
| `get_type_info_integer` | 2 rows (`int`, `int identity`) |
| `get_type_info_decimal` | 4 rows (`decimal`, `money`, `smallmoney`, `decimal() identity`) |
| `get_type_info_double` | **0 rows** (SQL Server reports `float` as `SQL_FLOAT` 6, not `SQL_DOUBLE` 8) |
| `get_type_info_bit` | 1 row (`bit`) |
| `get_type_info_varchar` | 1 row (`varchar`) |
| `get_type_info_wvarchar` | 6 rows (`nvarchar`, `sysname`, `date`, `time`, `datetime2`, `datetimeoffset`) |
| `get_type_info_timestamp` | 2 rows (`datetime`, `smalldatetime`) |
| `get_type_info_unknown_type` | 0 rows (`SQL_SUCCESS`, empty result set) |
| `get_type_info_invalid_type` | `[Microsoft][ODBC SQL Server Driver]Invalid SQL data type` (origin: driver) |
| `get_type_info_with_open_cursor` | `[Microsoft][ODBC SQL Server Driver]Invalid cursor state` |
| `get_type_info_after_prepare` | `SQLPrepare` success, call success, `SQLCloseCursor` success, `SQLExecute` `SQL_ERROR`/`HY010` |
| `get_type_info_then_metadata` | `SQLNumResultCols` 20; column 1 `TYPE_NAME`/`SQL_WVARCHAR`, 2 `DATA_TYPE`/`SQL_SMALLINT`, 19 `INTERVAL_PRECISION`/`SQL_SMALLINT` |
| `get_type_info_then_fetch` | first row column 1 is `sql_variant` (indicator 11) |

## Reference-derived rules

- **Syntax.** `SQLRETURN SQLGetTypeInfo(SQLHSTMT StatementHandle,
  SQLSMALLINT DataType)`.
- **`SQL_ALL_TYPES` (0).** Returns information about every supported type.
  Any other value is an ODBC SQL data type or a driver-specific type.
- **Return codes.** `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
  `SQL_INVALID_HANDLE`.
- **Ordering.** Rows are ordered by `DATA_TYPE`, then by how closely the type
  maps to the ODBC SQL type; with one row per host type this is `DATA_TYPE`
  ascending: `-9, -7, 3, 4, 8, 12, 93`.
- **Valid vs invalid type.** A type that is valid for the supported ODBC
  version but not supported by the driver returns an **empty result set**
  (`SQL_SUCCESS`, zero rows), not an error; the capture confirms this for
  `SQL_INTERVAL_YEAR` (101). A value that is neither an ODBC data type nor a
  driver-specific type is `SQL_ERROR`/`HY004`; the capture confirms 9999, and
  the SQL Server driver itself answers it (not the Driver Manager). The host
  keeps the set of valid ODBC SQL type codes to tell the two apart.
- **Cursor state.** The call returns a standard result set and opens a cursor.
  If a cursor is already open on the statement, the call is
  `SQL_ERROR`/`24000`; the capture shows the SQL Server driver returns it and
  the open cursor is not replaced or closed.
- **Prepared state.** A catalog call replaces the statement's query state.
  The capture shows `SQLExecute` after `SQLGetTypeInfo` is
  `SQL_ERROR`/`HY010`; the host clears the prepared state when it installs the
  catalog result.
- **Result-set columns.** The 19 reference columns above; additional
  driver-defined columns may follow column 19. `TYPE_NAME` is the name an
  application must use in `CREATE TABLE`/`ALTER TABLE`. `DATA_TYPE` is the
  concise type; for datetime/interval types `SQL_DATA_TYPE` is `SQL_DATETIME`/
  `SQL_INTERVAL` and `SQL_DATETIME_SUB` carries the subcode.
- **Statement handle and sequence.**
  - A null/bogus statement handle is `SQL_INVALID_HANDLE` (DM-screened).
  - The reference's before-connect `HY010` is unreachable: a statement cannot
    be allocated on an unconnected connection (`alloc_stmt_on_allocated_connection`
    captures the `08003` gate), so there is no separate before-connect
    scenario or host path.
  - `SQLDisconnect` invalidates the connection's statements (D1), so a call
    afterwards is `SQL_INVALID_HANDLE` (as captured).
- **Diagnostics.** The reference lists `HY004` (invalid type), `HY010`
  (function sequence), `24000` (invalid cursor state), `08S01`, `HY001`,
  `HY013`, `HYC00`, `HYT00`/`HYT01`, `40001`/`40003`, `HY117`, `IM001`, and
  the async states. This slice exercises the handle, cursor, and sequence
  paths; transport and memory states are covered elsewhere.
- **ANSI only.** The result set is read through the ANSI entrypoints; wide
  (`SQL...W`) forms are Phase 5.

## Replay plan

- **`DriverApi` surface.** Add a `get_type_info(statement, data_type)` method
  that calls the entrypoint and returns the return code. The runner does not
  need the result set: the fixture matches only `return`/`sql_state`, and the
  recorded `result` is reference-only. Later metadata/fetch steps read the
  cursor through the existing methods.
- **Call decoding.** The step args are `handle` (`"stmt"`/`"null"`),
  `dataType` (numeric, authoritative), `dataTypeName` (the symbol; map it to
  the same number for validation/readability), and `sqlAllTypes: true` when the
  value is 0.
- **Registry.** `"SQLGetTypeInfo"` is in `KNOWN_CALLS` and must be added to
  `SUPPORTED_CALLS` with an `execute_step` arm when the entrypoint lands. It is
  deliberately not in `SUPPORTED_CALLS` in the fixture commit.
- **`PENDING_REPLAY`.** No explicit entries are added. The fifteen
  flex/portable scenarios are auto-pending on the missing replay mapping (the
  `classify_scenario` reason), and the one `flex/dm` scenario
  (`get_type_info_null_handle`) never replays. The harness tests stay green.
- **Golden list.** When the mapping lands and the fifteen scenarios go green,
  add them to `replayable_scenarios_are_the_expected_set` in
  `test-harness/src/function_baseline_replay.rs` in the same commit; that test
  deliberately fails until the new replayable set is acknowledged.
- **Host-local, no sidecar request.** The call is fully host-local: no
  `proto/`, mock-sidecar, or sample change is required. The harness still spawns
  its mock sidecar for environment and connection setup, but `SQLGetTypeInfo`
  asks it for nothing; the golden replay exercises the host's static table.
  The `SQL...` samples are unaffected.
- **Assertions.** `step_matches`; `match` is `["return"]` for every successful
  call and `["return", "sql_state"]` for the `HY004`, `24000`, and `HY010`
  errors. No `result` field is matched.

Per-scenario replay outcome:

| Scenario | Now | After `SQLGetTypeInfo` lands |
|---|---|---|
| `get_type_info_all_types` | pending (no mapping) | green (`SQL_SUCCESS`) |
| `get_type_info_integer` | pending | green |
| `get_type_info_decimal` | pending | green |
| `get_type_info_double` | pending | green (host returns a row for 8; only `return` matched) |
| `get_type_info_bit` | pending | green |
| `get_type_info_varchar` | pending | green |
| `get_type_info_wvarchar` | pending | green |
| `get_type_info_timestamp` | pending | green |
| `get_type_info_unknown_type` | pending | green (host returns an empty result set for a valid unsupported type) |
| `get_type_info_invalid_type` | pending | green (host returns `SQL_ERROR`/`HY004` for an invalid type) |
| `get_type_info_after_disconnect` | pending | green (`SQL_INVALID_HANDLE`) |
| `get_type_info_null_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |
| `get_type_info_with_open_cursor` | pending | green (`SQL_ERROR`/`24000`; the driver, not the DM, returned it) |
| `get_type_info_after_prepare` | pending | green (`SQLExecute` `HY010`) |
| `get_type_info_then_metadata` | pending | green (metadata reads the catalog IRD) |
| `get_type_info_then_fetch` | pending | green (fetch/get-data read the catalog page) |

## Host-only conformance test

The coder writes a direct-FFI conformance test (for example
`test-harness/tests/statement_get_type_info.rs`) that pins the host-defined
surface the capture cannot portably assert:

- `SQL_ALL_TYPES` → `SQL_SUCCESS` with exactly **19 columns** in the
  reference order and names; `SQLNumResultCols` reports 19.
- Exactly **seven rows**, one per basic type, ordered by `DATA_TYPE`
  (`-9, -7, 3, 4, 8, 12, 93`); each row's `DATA_TYPE` and `DATA_TYPE`-family
  fields are consistent with the reference (`SQL_DATA_TYPE`/`SQL_DATETIME_SUB`
  for `SQL_TYPE_TIMESTAMP`).
- Each basic `DataType` value (−9, −7, 3, 4, 8, 12, 93) → `SQL_SUCCESS` with
  exactly that type's row.
- A valid ODBC type outside the seven (for example `SQL_INTERVAL_YEAR` 101, or
  `SQL_SMALLINT` 5) → `SQL_SUCCESS` with an **empty** result set.
- An invalid type (9999) → `SQL_ERROR`/`HY004`.
- The result set is readable with `SQLFetch`/`SQLGetData`; a null/closed
  statement is `SQL_INVALID_HANDLE`; an open cursor is `SQL_ERROR`/`24000`; a
  prepared statement is cleared by the call (`SQLExecute` → `HY010`).
- No sidecar is spawned or asked for the call: the test runs it host-locally.

## Conflicts / pending

- **SQL Server returns 20 columns.** Its result set adds `USERTYPE` after the
  reference's 19. The reference explicitly allows driver-defined columns beyond
  column 19, so the host returns the reference's 19. Not a capture/reference
  conflict.
- **`get_type_info_double` is an empty result set in the capture.** The SQL
  Server driver reports `float` as `SQL_FLOAT` (6), not `SQL_DOUBLE` (8), so
  the `DataType` 8 call has no rows. The host's scope includes `SQL_DOUBLE`, so
  it returns the type-8 row; the replay matches only `return` and stays green.
  The capture is the record of SQL Server's type surface, not a host
  expectation.
- **`get_type_info_unknown_type` agrees with the reference.** `SQL_INTERVAL_YEAR`
  (101) is valid for ODBC 3.x but unsupported by the SQL Server driver and
  returns `SQL_SUCCESS` with an empty result set. The host follows the same
  rule for any valid type outside its seven.
- **Before-connect `HY010` is unreachable; no scenario is captured.** A
  statement handle cannot exist on an allocated-but-unconnected connection:
  `SQLAllocHandle(SQL_HANDLE_STMT)` is `SQL_ERROR`/`08003`, already captured by
  `alloc_stmt_on_allocated_connection`. The reference's before-connect `HY010`
  therefore never reaches the driver, and a failed allocation plus a
  null-handle call would only duplicate `get_type_info_null_handle`. This is a
  reachability limit of the API, not a reference/capture conflict; the host has
  no separate before-connect path to implement.
- **`get_type_info_invalid_type` agrees with the reference.** `DataType` 9999
  is neither an ODBC type nor a driver-specific type, and the SQL Server driver
  itself returns `SQL_ERROR`/`HY004` (origin `driver`, diagnostic
  `[Microsoft][ODBC SQL Server Driver]Invalid SQL data type`). It is
  `flex/portable`; the host reproduces `HY004` while returning an empty result
  set for valid-but-unsupported types such as `SQL_INTERVAL_YEAR`.
- **DM-screened paths are reference-only.** The null handle is `flex/dm` and
  never replays. The after-disconnect invalid handle is `flex/portable` because
  the host also invalidates statements on disconnect (D1), as the existing
  after-disconnect statement scenarios do.
- **`24000` is the driver's, not the DM's.** The open-cursor diagnostic is
  `[Microsoft][ODBC SQL Server Driver]Invalid cursor state`, so
  `get_type_info_with_open_cursor` is `flex/portable`; the host must implement
  the reference's `24000` rule.
- **Captured rows are not portable.** The row values (and the SQL Server
  driver-specific type codes such as `-150`) are recorded for reference and
  never matched.
