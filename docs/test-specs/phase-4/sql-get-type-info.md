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
  below. No `PROTOCOL_VERSION` bump. The mock sidecar advertises the bit by
  default and withholds it with `MOCK_SIDECAR_TYPE_INFO=0`.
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

- **`DriverApi` surface.** `get_type_info(statement, data_type)` calls the
  entrypoint and returns the return code. The runner does not need the result
  set: the fixture matches only `return`/`sql_state`, and the recorded
  `result` is reference-only. Later metadata/fetch steps read the cursor
  through the existing methods.
- **Call decoding.** The step args are `handle` (`"stmt"`/`"null"`),
  `dataType` (numeric, authoritative), `dataTypeName` (the symbol; mapped to
  the same number for validation/readability), and `sqlAllTypes: true` when the
  value is 0.
- **Registry.** `"SQLGetTypeInfo"` is in `KNOWN_CALLS` and `SUPPORTED_CALLS`
  with the `execute_step` arm (calls `driver.get_type_info`) and the
  `data_type_code` helper in `test-harness/src/function_baseline_replay.rs`.
  The replay mapping has landed; no registry change is needed.
- **`PENDING_REPLAY`.** No explicit entries are added. The fifteen
  flex/portable scenarios are replayable and green, and the one `flex/dm`
  scenario (`get_type_info_null_handle`) never replays.
- **Golden list.** The fifteen flex/portable scenarios are already in
  `replayable_scenarios_are_the_expected_set` in
  `test-harness/src/function_baseline_replay.rs` (lines 4653-4667). This Slice
  1 spec revision changes no capture, scenario, `REQUIRED_SCENARIOS` entry,
  golden-list entry, or baseline (`test-data/expected/function-baselines.json`
  keeps its 16 `get_type_info` entries, matching `return`/`sql_state` only).
- **Type-name parity adds no scenario.** The parity tests under "Type-name
  parity with SQLColumns" are host/mock/JUnit behavior, not replay fixtures;
  no `PENDING_REPLAY` entry, no `SUPPORTED_CALLS`/`KNOWN_CALLS` change, and the
  golden list above is unchanged.
- **Host-local fallback / sidecar-backed default (ADR 0026).** In the
  fallback (withheld capability, e.g. `MOCK_SIDECAR_TYPE_INFO=0`) the call is
  fully host-local and the harness's mock sidecar is asked for nothing; the
  golden replay exercises the host's static table. With the mock's default
  `supports_type_info` advertisement the host sends `get_type_info` and the
  mock answers the version-family table, so the same fifteen scenarios replay
  green against the sidecar-backed path too (they match `return`/`sql_state`
  only). `call_attribution("SQLGetTypeInfo")` is no longer unconditionally
  `HostLocal` (see the test plan); that attribution change does not change any
  scenario result.
- **Assertions.** `step_matches`; `match` is `["return"]` for every successful
  call and `["return", "sql_state"]` for the `HY004`, `24000`, and `HY010`
  errors. No `result` field is matched.

Per-scenario replay outcome (fallback and sidecar-backed):

| Scenario | Classification | Outcome |
|---|---|---|
| `get_type_info_all_types` | flex / portable (golden) | green (`SQL_SUCCESS`) in both capability states |
| `get_type_info_integer` | flex / portable (golden) | green |
| `get_type_info_decimal` | flex / portable (golden) | green |
| `get_type_info_double` | flex / portable (golden) | green (host and mock return a row for 8; only `return` matched) |
| `get_type_info_bit` | flex / portable (golden) | green |
| `get_type_info_varchar` | flex / portable (golden) | green |
| `get_type_info_wvarchar` | flex / portable (golden) | green |
| `get_type_info_timestamp` | flex / portable (golden) | green |
| `get_type_info_unknown_type` | flex / portable (golden) | green (empty result set for a valid unsupported type) |
| `get_type_info_invalid_type` | flex / portable (golden) | green (`SQL_ERROR`/`HY004` from the host fallback or the backend) |
| `get_type_info_after_disconnect` | flex / portable (golden) | green (`SQL_INVALID_HANDLE`, before any request) |
| `get_type_info_null_handle` | flex / dm | never replays; host/ABI test pins `SQL_INVALID_HANDLE` |
| `get_type_info_with_open_cursor` | flex / portable (golden) | green (`SQL_ERROR`/`24000`; the driver, not the DM, returned it) |
| `get_type_info_after_prepare` | flex / portable (golden) | green (`SQLExecute` `HY010`) |
| `get_type_info_then_metadata` | flex / portable (golden) | green (metadata reads the catalog IRD) |
| `get_type_info_then_fetch` | flex / portable (golden) | green (fetch/get-data read the catalog page) |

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
- Exactly **18 rows**, one per host table row, ordered by `DATA_TYPE`
  (`-9, -8, -7, -5, -3, 1, 3, 4, 5, 7, 8, 9, 10, 11, 12, 91, 92, 93`); each
  row's `DATA_TYPE` and `DATA_TYPE`-family fields are consistent with the
  reference (`SQL_DATA_TYPE`/`SQL_DATETIME_SUB` for the datetime types).
- Each published `DataType` value (−9, −8, −7, −5, −3, 1, 3, 4, 5, 7, 8, 9,
  10, 11, 12, 91, 92, 93) → `SQL_SUCCESS` with exactly that type's row.
- A valid ODBC type outside the 18 (for example `SQL_INTERVAL_YEAR` 101,
  `SQL_LONGVARBINARY` −4, or `SQL_GUID` 144) → `SQL_SUCCESS` with an
  **empty** result set.
- An invalid type (9999) → `SQL_ERROR`/`HY004`.
- The result set is readable with `SQLFetch`/`SQLGetData`; a null/closed
  statement is `SQL_INVALID_HANDLE`; an open cursor is `SQL_ERROR`/`24000`; a
  prepared statement is cleared by the call (`SQLExecute` → `HY010`).
- With the capability withheld, no sidecar is asked for the call: the test
  runs it host-locally.

## ADR 0026 Slice 1 test plan (the coder's checklist)

ADR 0026 remains Proposed; Slice 1 adds the wire, the capability-gated host
branch (fallback unchanged), the server SDK classification/authorization, the
mock handler, the Rust sample handler, the C#/Java compile arms, the tests,
and the docs in one PR. No `PROTOCOL_VERSION` bump. The fixture commit for
this task is this spec revision only: no capture, scenario,
`REQUIRED_SCENARIOS`, golden-list, or baseline change. One line per test or
scenario.

### Proto and wire

- `hello_request_supports_type_info_bytes_are_pinned` — `HelloRequest` field 13 (tag `0x68`) encodes `supports_type_info = true` as `[0x68, 0x01]`; absent decodes false.
- `hello_response_supports_type_info_bytes_are_pinned` — `HelloResponse` field 18 (tag `0x90 0x01`) encodes true as `[0x90, 0x01, 0x01]`; absent decodes false, a default reply adds no bytes, and field 17 (`supports_raw_sql`) and field 19 (reserved for ADR 0027 `supports_txn_capable`) stay distinct/absent.
- `get_type_info_request_bytes_are_pinned` — `Request.get_type_info = 44` carries `GetTypeInfoRequest { connection_id = 1, statement_id = 2, data_type = 3, max_rows = 4, max_bytes = 5 }`; field numbers/tag bytes pinned and a round-trip decodes equal.
- `get_type_info_request_absent_fields_decode_defaults` — absent `data_type`/`max_rows`/`max_bytes` decode 0 and a default-valued request adds no bytes.
- `schema_compat` — `PROTO_COMPAT_BASE=main; cargo test -q -p flex-odbc-proto --test schema_compat` passes: the new request and hello fields are additive with no `PROTOCOL_VERSION` bump.
- `operation_governed_partition_is_24_and_11` — `crates/flex-odbc-proto/build.rs` `GOVERNED` gains `get_type_info` (24 governed, 11 exempt); `crates/flex-odbc-server/src/authorization.rs` `request_context` has the `GetTypeInfo` arm; `sdk/src/session.rs` `InFlight::from_body` returns `(Some(connection_id), Some(statement_id))` so a `CancelRequest` targets an in-flight type-info call and the server answers it `HY008`.
- Exhaustive `HelloRequest`/`HelloResponse` literals gain the field: `HelloRequest` in `sdk/src/ipc/grpc.rs:1332`, `sdk/src/sidecar.rs:826`, `crates/flex-odbc-server/src/tests.rs:302`; `HelloResponse` in `sdk/src/ipc/grpc.rs:1362`, `sdk/src/odbc/connect.rs:883`, `sdk/src/odbc/ffi/cancel.rs:453`, `sdk/src/odbc/ffi/env.rs:594`, `:654`, `:852`, `test-harness/src/grpc_conformance.rs:616`, `:678`, `test-harness/src/bin/mock_sidecar/mod.rs:3673`, `tools/perf/src/mock/server.rs:343`, `samples/rust-sample/src/view/response_factory.rs:218`. `SidecarCapabilities` literals use `..Default::default()` and need no edit; the struct and `From<&HelloResponse>` add the field.
- C#/Java compile arms — the generated builders are optional, but `samples/csharp-sample/src/Server/GrpcService.cs` (`GovernedOperation` line 261, `BuildContext` line 339) and `samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java` (`governedOperation` line 238, `buildContext` line 278) gain the `get_type_info` arm; the full handlers and advertisement follow the `sample-csharp-<fn>`/`sample-java-<fn>` tasks and a sample that does not implement the request does not advertise the bit.
- `samples/rust-sample` — `controller/mod.rs` `route` gains the `GetTypeInfo` arm; its hello advertises `supports_type_info` and its table is consistent with its own `SQLColumns` `TYPE_NAME` output.

### Mock sidecar

- `type_info_advertised` — the hello reply advertises `supports_type_info = true` by default; `MOCK_SIDECAR_TYPE_INFO=0` withholds it (false), mirroring `wide_decimal_advertised`.
- Default ODBC 3.x table — 15 rows: the 12 non-datetime host rows plus 91/92/93, with the host names/attributes and `SQLColumns`-consistent `TYPE_NAME`s.
- Default ODBC 2.x table — with `SQL_OV_ODBC2` set, 15 rows: the 12 non-datetime rows plus 9/10/11, with approximate-numeric `COLUMN_SIZE` 24 (`SQL_REAL`) and 53 (`SQL_FLOAT`/`SQL_DOUBLE`).
- Filtering and order — `SQL_ALL_TYPES` returns all; a published `data_type` returns its row(s); valid-unsupported 101/-80/144/6/-6 return empty `success = true`; 9999 returns `success = false`/`HY004`; rows ordered by `DATA_TYPE` then `TYPE_NAME` ascending.
- `type_info_report_line` — a successful call writes `request get_type_info` to the mock report.
- `MOCK_SIDECAR_MODE=type-info-distinct` — a driver-specific code plus more than 500 rows (or a byte-bounded page) with `has_more = true`, forcing a real `FetchRequest`; the test proves the host installed the backend rows (not its 18-row table) and asserts `request get_type_info` and `request fetch`.
- `MOCK_SIDECAR_MODE=type-info-fail` — failed reply (`success = false`, e.g. `HY000`) mapped through the reply; the statement's prepared state is preserved.
- `MOCK_SIDECAR_MODE=type-info-no-result` — `success = true` without `Result` → `HY000`.
- `MOCK_SIDECAR_MODE=type-info-no-page` — `success = true` with `Result` and no `Page` → valid empty first page (19 columns, 0 rows, row count 0).
- `MOCK_SIDECAR_MODE=type-info-malformed-page` — invalid static-cursor `row_count`/`first_row` (or an invalid column nullability) → `HY000` and local state cleared.
- `MOCK_SIDECAR_MODE=type-info-static` — static/bookmark catalog cursor: sets 1-based `Row.bookmark`, `Page.row_count`/`first_row`, and honors `start_row`/`bookmark`/`bookmark_offset` on `FetchRequest`.
- `MOCK_SIDECAR_MODE=type-info-warn` — `success = true` with a warning diagnostic on the reply → host `SQL_SUCCESS_WITH_INFO` and the catalog installed.
- `MOCK_SIDECAR_MODE=hang-get-type-info` / `cancel-get-type-info` — the existing hang/cancel modes work once `request_name` names the request; the timeout test uses `SQL_ATTR_QUERY_TIMEOUT`, the cancel test `SQLCancel` (`HY008`).
- Mock arms — `request_name` (`mod.rs:1832`), `unimplemented_reply` (`:1876`, `SQLGetTypeInfo`), `page_bounds_violation` (`:2960`), and `CatalogCursor` bookmark/`Row.bookmark` handling.

### SDK conformance (`test-harness/tests/statement_get_type_info.rs` and parity)

- `get_type_info_fallback_table` — with `MOCK_SIDECAR_TYPE_INFO=0`: the host-local 18-row dual-family table, 19 columns, filtering, valid-unsupported empty, 9999 `HY004`, and no `get_type_info` request in the report.
- `get_type_info_sidecar_odbc3` — mock default: 15 rows (12 + 91/92/93), backend rows installed verbatim, `request get_type_info` in the report.
- `get_type_info_sidecar_odbc2` — mock default with `SQL_OV_ODBC2`: 15 rows (12 + 9/10/11), approximate-numeric `COLUMN_SIZE` 24/53, and no host remap.
- `get_type_info_columns_data_type_parity_odbc2` — sidecar-backed `SQLGetTypeInfo` `DATA_TYPE` matches `SQLColumns` `DATA_TYPE` under ODBC 2.x.
- `get_type_info_distinct_table` — distinct-table mode: the driver-specific code and >500 rows are installed and a second page arrives via `FetchRequest`.
- `get_type_info_valid_unsupported_empty` — codes 101, -80, 144, 6, -6 each return `SQL_SUCCESS` with the 19 columns and zero rows.
- `get_type_info_invalid_type` — 9999 returns `SQL_ERROR`/`HY004` from the backend.
- `get_type_info_backend_failure` — failure mode maps the backend SQLSTATE and preserves prepared state.
- `get_type_info_missing_result` — no-result mode is `HY000` and clears local state.
- `get_type_info_missing_page` — no-page mode installs an empty first page (row count 0).
- `get_type_info_malformed_page` — malformed-page mode is `HY000` and clears local state.
- `get_type_info_multi_page_fetch` — a `has_more` page followed by `SQLFetch` sends `FetchRequest` and returns the remaining rows.
- `get_type_info_metadata_via_ird` — `SQLNumResultCols`/`SQLDescribeCol`/`SQLColAttribute` read the sidecar-backed IRD (19 reference columns, optional columns passed through after 19).
- `get_type_info_static_bookmarks` — static/bookmark mode: `SQLFetchScroll` bookmark positioning and column 0 bookmarks read `Row.bookmark`.
- `get_type_info_open_cursor_24000` — an open cursor returns `SQL_ERROR`/`24000` before any request on both paths.
- `get_type_info_state_rules` — success clears prepared state (`SQLExecute` `HY010`); backend rejection preserves it; malformed success, timeout (`HYT00`), a locally tripped cancel, and an in-flight cancel answered `HY008` clear it; `SQL_NEED_DATA` is `HY010`.
- `get_type_info_handles` — null/stale/disconnected handles are `SQL_INVALID_HANDLE`.
- `get_type_info_success_with_info` — a `SUCCESS_WITH_INFO` reply installs the catalog and returns the warning with its diagnostic.
- `type_info_mock_host_table_parity` — the mock's default type-info table (per effective ODBC version) and valid-type set match the host fallback table while the fallback exists.
- `get_type_info_w_sidecar` — the wide entrypoint shares the sidecar-backed path and installs the identical 19-column result set (detail in `docs/test-specs/phase-5/sql-get-type-info-w.md`).

### Existing tests to revise

- `test-harness/tests/catalog_call_template.rs:1327-1365` — keep the template/preamble assertions but allow the capability-gated request; remove the "`get_type_info` is host-local and must not send a request" assertion at line 1361.
- `test-harness/tests/statement_get_type_info.rs` — fallback assertions on the withheld bit (`MOCK_SIDECAR_TYPE_INFO=0`); sidecar-backed assertions on the default mock.
- `test-harness/tests/statement_catalog_type_names.rs:81` — parity for the default mock's version-family table and the fallback's 18 rows.
- `test-harness/tests/statement_static_cursor.rs:566-620` — `static_host_catalog_is_served_locally`: withheld bit for the host-local assertion plus a sidecar-backed counterpart.
- `test-harness/tests/statement_bookmarks.rs:393-459` — `host_local_catalog_pages_carry_bookmarks`: withheld bit plus a sidecar-backed bookmark test.
- `test-harness/tests/stmt_state_conformance.rs:1779` — `get_type_info_resets_the_catalog_state` on the sidecar path (mock default).
- `test-harness/tests/domain_types.rs:2516-2635` — the `type_info.rs` source scan stays while the fallback exists (reads `BASIC` at 2618-2628).
- `test-harness/src/function_baseline_replay.rs:718` — `call_attribution`: `SQLGetTypeInfo` is no longer unconditionally host-local (sidecar-backed by default; host-local only with the capability withheld).
- `test-harness/tests/grpc_conformance.rs:1635` — replace `assert_eq!(call_attribution("SQLGetTypeInfo"), HostLocal)` with the capability-aware attribution.
- `sdk/abi-tests/tests/catalog_type_info.rs` — `get_type_info_through_the_dll` (line 14) and `get_type_info_w_through_the_dll` (line 222): withheld bit for the host-local assertions plus a sidecar-backed ABI check.
- `tools/client-simulator/tests/replay_catalog.rs` — the mock-backed catalog replay (`expected_catalog_calls` at 68/78/88; test at 95) stays green with the mock's `supports_type_info` default.
- `sdk/src/odbc/ffi/catalog.rs:850-864` — the `max_bytes` test helper gains the `GetTypeInfoRequest` arm (and the catalog-budget test covers it).
- `sdk/src/odbc/ffi/statement/mod.rs:97-130` (`map_catalog_page`) and `sdk/src/odbc/result_set.rs:836-840` — split the catalog mapping policy from the sidecar-backed flag so type-info rows are not remapped (decision 4); the existing `SQLColumns` ODBC 2.x mapping tests stay green.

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
  gate (`HelloResponse.supports_type_info`), the `get_type_info` request, and
  the mock default table are specified in ADR 0026 and the Slice 1 test plan
  above, not yet implemented. Until Slice 1 lands, the existing behavior is the
  fallback. After it lands, the fallback assertions run with the capability
  withheld (e.g. `MOCK_SIDECAR_TYPE_INFO=0`) and the sidecar-backed assertions
  run against the mock default; the phase-10 F5 scenarios 2.7/2.8/2.10 remain
  fallback-only. This Slice 1 fixture commit changes only this spec and the
  phase-5/phase-10 specs: the 16 baseline entries, 15 replay scenarios, and
  replay mapping stay unchanged. The existing Reference digest above was
  sufficient; the Microsoft reference page was not re-fetched for this
  revision.
