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

The phase-4 slice implements **seven basic types** and returns one row for each,
in the reference's `DATA_TYPE` order (the Phase 10 revision above grows the
table to 18 rows):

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

**Phase-4 slice (now the fallback).** In the phase-4 slice `SQLGetTypeInfo` was
**host-local**: no `get_type_info` request was added, and no `proto/`,
mock-sidecar, or sample change was needed. Under ADR 0026 the call is
capability-gated: when the sidecar's `HelloResponse.supports_type_info` is
absent or false, the host-local path described in this subsection is unchanged
(the fallback); when the sidecar advertises `supports_type_info`, the
sidecar-backed contract in the next subsection applies. The reference digest,
19-column table, scenarios, expected outcomes, and replay plan below stay as
they are; the scenarios match `return`/`sql_state` only, so all 16 baseline
entries / 15 replay scenarios stay green on both paths.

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

### ADR 0026: capability-gated sidecar path (the coder's contract)

ADR 0026 adds an additive, capability-gated backend path while keeping the
host-local 18-row table as the fallback. This subsection records the contract
at spec level; [ADR 0026](../../adr/0026-type-info-request.md) is authoritative
for the full wire, host, backend, and mock/sample detail.

- **Capability gate.** `HelloResponse.supports_type_info` (field 18; host
  request bit `HelloRequest.supports_type_info` = 13). Absent or false keeps
  the fallback above unchanged, with no request sent. True enables the path
  below. No `PROTOCOL_VERSION` bump.
- **Request and reply.** The host sends `GetTypeInfoRequest`
  (`Request.get_type_info = 44`: `connection_id`, `statement_id`, `data_type`,
  `max_rows`, `max_bytes`), with `data_type` forwarded unchanged (the host
  does not apply `is_valid_sql_type` on this path) and `max_rows`/`max_bytes`
  at the catalog defaults. The reply is the existing `OperationResponse` with
  `Result` and the first bounded `Page`; later pages use the existing `fetch`
  request keyed by `(connection_id, statement_id)`. The call is governed,
  statement-scoped, bounded by `SQL_ATTR_QUERY_TIMEOUT`, and cancellable.
- **Backend owns the rows.** The backend owns the 19 reference columns (names,
  order, types, nullability) plus optional columns passed through verbatim
  after column 19; `SQL_ALL_TYPES` returns the types the backend publishes; a
  valid ODBC type the backend does not publish returns the 19 columns with zero
  rows (`SQL_SUCCESS`); an unsupported/invalid value is a failed reply with
  `HY004` from the backend; ordering is `DATA_TYPE`, then closeness to the ODBC
  SQL type (data-source-defined before user-defined), generalizable as
  `DATA_TYPE` then `TYPE_NAME`, both ascending. The host does not sort, filter,
  or remap the rows.
- **Backend owns the version code family.** Under the effective ODBC 3.x (the
  default unless `SQLSetEnvAttr` set `SQL_OV_ODBC2`) the backend reports
  91/92/93 and not 9/10/11; under ODBC 2.x it reports 9/10/11 and not 91/92/93,
  and reports the ODBC 2.x binary precision as approximate-numeric
  `COLUMN_SIZE` (24 for `SQL_REAL`, 53 for `SQL_FLOAT`/`SQL_DOUBLE`). The host
  does not remap type-info rows (unlike `SQLColumns`); the host-local 18-row
  dual-family table is a documented fallback deviation.
- **One-directional parity.** Every `SQLColumns` `TYPE_NAME` resolves to a
  `SQLGetTypeInfo` row with `SEARCHABLE` 2 or 3, and the `DATA_TYPE` families
  agree for the effective ODBC version. A capability-advertising backend owns
  its `TYPE_NAME`s and may publish extra types; the old "host catalog is the
  authority" wording applies to the fallback only.
- **State rules.** A valid success installs the catalog result and clears
  prepared state (`SQLExecute` afterwards is `HY010`). A backend rejection
  reply (`success = false`, including `HY004`) leaves the statement unchanged
  (and the backend leaves its state unchanged). A malformed success reply, a
  timeout, a cancel (including an in-flight cancel answered `HY008`), a
  transport failure, or an unexpected reply clears the local prepared/result
  state (`SQLExecute` afterwards is `HY010`), because the backend may have
  committed. The `SQL_NEED_DATA` (`HY010`), open-cursor (`24000`), and handle
  gates are shared with the fallback.
- **Static cursor and bookmarks.** When the sidecar advertises
  `supports_static_cursor`/`supports_bookmarks`, a sidecar-backed static
  catalog cursor sets 1-based `Row.bookmark`, reports `row_count`/`first_row`,
  and honors `start_row`/`bookmark`/`bookmark_offset`; the mock and samples
  implement this for type-info.

## Type-name parity with SQLColumns

**Phase 10 revision.** The host `SQLGetTypeInfo` table is now 18 ANSI-named rows
in `DATA_TYPE` order: `-9 wvarchar`, `-8 wchar`, `-7 bit`, `-5 bigint`,
`-3 varbinary`, `1 char`, `3 decimal`, `4 integer`, `5 smallint`, `7 real`,
`8 double precision`, `9 date`, `10 time`, `11 timestamp`, `12 varchar`,
`91 date`, `92 time`, `93 timestamp`. The phase-4 seven-name table below records
the slice that established parity; the `SQL_WVARCHAR` spelling it chose
(`nvarchar`) is superseded by `wvarchar`, so `test-harness/src/bin/mock_sidecar.rs`
`type_name(SQL_WVARCHAR)` is `"wvarchar"` again. The mock publishes the names
for the columns its sample catalog exposes, and every one must resolve to a
host row with `SEARCHABLE` 2 or 3.

**ADR 0026 amendment.** On the sidecar-backed path (`supports_type_info`
true), a capability-advertising backend owns its `TYPE_NAME`s and `DATA_TYPE`
families; the parity invariant is one-directional (every `SQLColumns`
`TYPE_NAME` resolves to a `SQLGetTypeInfo` row with `SEARCHABLE` 2 or 3, and
the `DATA_TYPE` families agree for the effective ODBC version). The
"host catalog is the authority" wording below applies to the host-local
fallback only (withheld capability, e.g. `MOCK_SIDECAR_TYPE_INFO=0`). The
phase-10 F5 scenarios 2.7/2.8/2.10 in
`docs/test-specs/phase-10/type-binding-conformance.md` describe the fallback
table only; on the sidecar-backed path the backend reports one datetime family
per effective ODBC version and owns the ODBC 2.x approximate-numeric
`COLUMN_SIZE` (24/53).

In the fallback, `SQLColumns` is sidecar-backed, so its `TYPE_NAME` is
data-source-dependent and each backend chooses it; the host-local
`SQLGetTypeInfo` publishes the driver's canonical names. An application
(Power BI in particular) matches the two result sets by exact `TYPE_NAME`, so
the sidecar column catalogs must publish the same names the host publishes.

### Chosen set

`TYPE_NAME` equals `LOCAL_TYPE_NAME`, in `DATA_TYPE` order:

| `DATA_TYPE` | SQL type | `TYPE_NAME` | `SQLColumns` sidecar (before) | `SEARCHABLE` |
|---|---|---|---|---|
| -9 | `SQL_WVARCHAR` | `nvarchar` | `wvarchar` (changed) | 3 (`SQL_SEARCHABLE`) |
| -7 | `SQL_BIT` | `bit` | `bit` | 2 (`SQL_PRED_BASIC`) |
| 3 | `SQL_DECIMAL` | `decimal` | `decimal` | 2 |
| 4 | `SQL_INTEGER` | `integer` | `int` (changed) | 2 |
| 8 | `SQL_DOUBLE` | `double precision` | `double` (changed) | 2 |
| 12 | `SQL_VARCHAR` | `varchar` | `varchar` | 3 |
| 93 | `SQL_TYPE_TIMESTAMP` | `timestamp` | `timestamp` | 3 |

### Side changed

The phase-4 slice changed only the sidecar side. Phase 10 grows the host
`SQLGetTypeInfo` catalog to 18 rows and publishes `wvarchar`, so the mock
`type_name` changes are:

- `test-harness/src/bin/mock_sidecar.rs`, `type_name`: `SQL_INTEGER` `"int"` ->
  `"integer"`, `SQL_WVARCHAR` `"wvarchar"` -> `"nvarchar"` (phase 4), then back
  to `"wvarchar"` (phase 10), `SQL_DOUBLE` `"double"` -> `"double precision"`.
- `samples/java-sample/src/main/java/dev/flexconnect/odbc/model/ColumnCatalog.java`,
  `typeName`: the phase-4 three changes; its data-source spellings are not
  required to cover the host's 18-row set.

The other four names (`bit`, `decimal`, `varchar`, `timestamp`) already agree.
`ProcedureColumnsCatalog.java` is `SQLProcedureColumns`, not `SQLColumns`, and
is out of scope.

### Rationale

- `SQLGetTypeInfo.TYPE_NAME` is the driver-published DDL name: the reference
  says applications must use it in `CREATE TABLE` and `ALTER TABLE`, and the
  host's basic-type table is the frozen host-defined contract (seven rows in
  this slice, 18 in Phase 10).
- `SQLColumns.TYPE_NAME` is data-source-dependent, so in the fallback the two
  sidecar adapters conform to the driver's names rather than the driver
  conforming to a backend's spelling. On the sidecar-backed path ADR 0026
  reverses that authority for a capability-advertising backend, which owns its
  own `TYPE_NAME`s.
- The reference leaves the concrete type names driver-defined, so neither side
  is a reference conflict; the capture's SQL Server spellings (`int`,
  `nvarchar`, ...) are reference-only and never matched.
- Every host row already carries `SEARCHABLE` 2 (`SQL_PRED_BASIC`, the
  reference's ODBC 2.x `SQL_ALL_EXCEPT_LIKE`) or 3 (`SQL_SEARCHABLE`), so name
  alignment alone satisfies the searchable requirement; no new searchability
  metadata is needed.

### Invariant

> Every `SQLColumns` row's `TYPE_NAME` resolves to a `SQLGetTypeInfo` row whose
> `SEARCHABLE` is 2 or 3, and the `DATA_TYPE` families agree for the effective
> ODBC version.

The invariant is one-directional: a backend may publish extra `SQLGetTypeInfo`
types that no `SQLColumns` row names. The parity test below asserts it against
the mock and the host catalog for the fallback, and (per ADR 0026) against the
mock's version-family table for the sidecar-backed default.

### No capture change

The `get_columns`/`get_type_info` captures match only `return`/`sql_state`;
their result rows are reference-only (`function-baselines.json` records the SQL
Server driver's own type names but never matches them). This change adds no
scenario, changes no `match`, leaves `REQUIRED_SCENARIOS` and
`function-baselines.json` untouched, and needs no re-capture.

### Reference digest (verbatim)

From [SQLColumns function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolumns-function?view=sql-server-ver17)
and [SQLGetTypeInfo function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgettypeinfo-function?view=sql-server-ver17):

**Returns (both functions):** SQL_SUCCESS, SQL_SUCCESS_WITH_INFO,
SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.

**`SQLColumns` — `TYPE_NAME`, column 6, Varchar not NULL:**

> Data source-dependent data type name; for example, "CHAR", "VARCHAR",
> "MONEY", "LONG VARBINAR", or "CHAR ( ) FOR BIT DATA".

**`SQLGetTypeInfo` — `TYPE_NAME`, column 1, Varchar not NULL:**

> Data source-dependent data-type name; for example, "CHAR()", "VARCHAR()",
> "MONEY", "LONG VARBINARY", or "CHAR ( ) FOR BIT DATA". Applications must use
> this name in **CREATE TABLE** and **ALTER TABLE** statements.

**`SQLGetTypeInfo` — `SEARCHABLE`, column 9, Smallint not NULL:**

> How the data type is used in a **WHERE** clause: SQL_PRED_NONE if the column
> cannot be used in a **WHERE** clause. (This is the same as the
> SQL_UNSEARCHABLE value in ODBC 2.*x*.) SQL_PRED_CHAR if the column can be used
> in a **WHERE** clause, but only with the **LIKE** predicate. (This is the same
> as the SQL_LIKE_ONLY value in ODBC 2.*x*.) SQL_PRED_BASIC if the column can be
> used in a **WHERE** clause with all the comparison operators except **LIKE**
> (comparison, quantified comparison, **BETWEEN**, **DISTINCT**, **IN**,
> **MATCH**, and **UNIQUE**). (This is the same as the SQL_ALL_EXCEPT_LIKE value
> in ODBC 2.*x*.) SQL_SEARCHABLE if the column can be used in a **WHERE** clause
> with any comparison operator.

**`SQLGetTypeInfo` — `DataType` argument and the DDL note:**

> The SQL data type. This must be one of the values in the SQL Data Types
> section of Appendix D: Data Types, or a driver-specific SQL data type.
> SQL_ALL_TYPES specifies that information about all data types should be
> returned.

> Applications must use the type names returned in the TYPE_NAME column of the
> **SQLGetTypeInfo** result set in **ALTER TABLE** and **CREATE TABLE**
> statements.

The per-function SQLSTATE digests are unchanged and remain in this spec's
"Reference-derived rules" and in `docs/test-specs/phase-4/sql-columns.md`; the
parity rule adds no SQLSTATE path. `HY004` (invalid `DataType`) is the only
`SQLGetTypeInfo` state relevant here, and it is already covered.

### Tests for the coder (not in the fixture commit)

These would be red before the implementation, so they are specified here, not
written in the fixture commit. Names follow the entrypoint without the `SQL`
prefix.

1. `columns_type_names_resolve_to_get_type_info` — a harness test (for example
   in `test-harness/tests/statement_columns.rs`) that calls `columns` on a
   connected statement and reads every row's `TYPE_NAME` (column 6,
   `SQL_C_CHAR`), then closes the cursor, calls `get_type_info(stmt,
   SQL_ALL_TYPES)` and reads the seven rows' `TYPE_NAME` (column 1) and
   `SEARCHABLE` (column 9). It asserts (a) every `SQLColumns` `TYPE_NAME`
   resolves to a `SQLGetTypeInfo` row, (b) that row's `SEARCHABLE` is 2 or 3,
   and (c) the three previously mismatched names are `integer`, `nvarchar`, and
   `double precision`.
2. `statement_columns` (mock coverage pin) — `test-harness/tests/statement_columns.rs`
   currently asserts only row 0's `TYPE_NAME` is `"int"`. Update it to
   `"integer"` and add pins for the other two changed names (`"nvarchar"` on
   `customers.name`, `"double precision"` on `customers.rating`) and the
   unchanged four.
3. `columnsTypeNamesMatchTheHostCatalog` — a Java JUnit catalog test
   (`samples/java-sample/src/test`) that drives `ColumnCatalog` and pins all
   seven names against the canonical set. Update the existing
   `H2WireBackendTest.getColumnsReturnsTheSampleCatalog` assertion from
   `"int"` to `"integer"`.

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
- **Type-name parity adds no scenario.** The parity tests under "Type-name
  parity with SQLColumns" are host/mock/JUnit behavior, not replay fixtures;
  no `PENDING_REPLAY` entry, no `SUPPORTED_CALLS`/`KNOWN_CALLS` change, and the
  golden list above is unchanged.
- **Host-local fallback / sidecar-backed default (ADR 0026).** In the
  fallback (withheld capability, e.g. `MOCK_SIDECAR_TYPE_INFO=0`) the call is
  fully host-local and the harness's mock sidecar is asked for nothing; the
  golden replay exercises the host's static table. With the mock's default
  `supports_type_info` advertisement the host sends `get_type_info` and the
  mock answers the version-family table, so the same scenarios replay green
  against the sidecar-backed path too (they match `return`/`sql_state` only).
  The `SQL...` samples are unaffected in this spec's scope.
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

These assertions apply to the **host-local fallback** (withheld capability,
e.g. `MOCK_SIDECAR_TYPE_INFO=0`). The sidecar-backed mock default is covered by
the ADR 0026 contract assertions above (backend-owned version-family table,
filtering, ordering, state rules, multi-page fetch, static cursor/bookmarks),
pinned in the same test file and the parity/state tests named in ADR 0026 §7.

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
- With the capability withheld, no sidecar is asked for the call: the test
  runs it host-locally.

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
- **ADR 0026 sidecar path (Slice 1, pending implementation).** The capability
  gate (`HelloResponse.supports_type_info`) and the `get_type_info` request
  are specified in ADR 0026, not yet implemented. Until Slice 1 lands, the
  existing behavior is the fallback. After it lands, the fallback assertions
  run with the capability withheld (e.g. `MOCK_SIDECAR_TYPE_INFO=0`) and the
  sidecar-backed assertions run against the mock default; the phase-10 F5
  scenarios 2.7/2.8/2.10 remain fallback-only.
