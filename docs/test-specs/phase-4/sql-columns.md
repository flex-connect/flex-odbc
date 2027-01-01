# SQLColumns (Phase 4)

## Reference

- [SQLColumns function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolumns-function?view=sql-server-ver17)
  — syntax, the four filters (`CatalogName`/`NameLength1`, `SchemaName`/
  `NameLength2`, `TableName`/`NameLength3`, `ColumnName`/`NameLength4`), return
  codes, diagnostics, the 18-column result set, and the `TABLE_CAT`,
  `TABLE_SCHEM`, `TABLE_NAME`, `ORDINAL_POSITION` ordering rule.
- [Arguments in Catalog Functions](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/arguments-in-catalog-functions?view=sql-server-ver17)
  — `CatalogName` is a literal value argument (not a pattern); `SchemaName`,
  `TableName`, and `ColumnName` are pattern value arguments when
  `SQL_ATTR_METADATA_ID` is `SQL_FALSE` (the default), and all four are
  identifier arguments when it is `SQL_TRUE`.
- [Pattern Value Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/pattern-value-arguments?view=sql-server-ver17)
  — `_` is one character, `%` is zero or more, the escape character is
  driver-specific, a null pointer is unconstrained (equivalent to `%`), and a
  valid zero-length pattern matches only the empty string.
- `um/sql.h` and `um/sqlext.h` (Windows SDK 10.0.26100.0) — `SQL_NTS` (-3) and
  the ANSI entrypoint signature.

ANSI `SQLColumns` only. `SQLColumnsW` is Phase 5 and out of scope.

## Scope of this slice

`SQLColumns` is **sidecar-backed**, like `SQLTables`: the backend owns the
column catalog, the host forwards the four filters, and the backend returns the
rows. The SQL Server capture is the oracle only for the call's **shape**: return
codes, `SQLSTATE`s, filter/wildcard behavior, sequence rules, and the
result-set columns. The captured row values (the SQL Server schema, its system
catalog views, `TABLE_CAT = flex_odbc_test`, and so on) are **backend-specific
and reference-only**; no scenario matches `result`. The mock sidecar and the
CSV-backed samples expose the `customers` and `orders` columns, and their own
host-only/mock and sample tests pin the rows they return.

### Result-set columns (reference)

| # | Name | Data type | Comments |
|---|---|---|---|
| 1 | `TABLE_CAT` | `Varchar` | Catalog name; NULL if not applicable. |
| 2 | `TABLE_SCHEM` | `Varchar` | Schema name; NULL if not applicable. |
| 3 | `TABLE_NAME` | `Varchar` not NULL | Table name. |
| 4 | `COLUMN_NAME` | `Varchar` not NULL | Column name. |
| 5 | `DATA_TYPE` | `Smallint` not NULL | Concise ODBC SQL data type (datetime/interval use the concise code). |
| 6 | `TYPE_NAME` | `Varchar` not NULL | Data-source-dependent type name. |
| 7 | `COLUMN_SIZE` | `Integer` | Maximum length, display characters, or precision per type. |
| 8 | `BUFFER_LENGTH` | `Integer` | Bytes transferred for `SQL_C_DEFAULT`. |
| 9 | `DECIMAL_DIGITS` | `Smallint` | Digits right of the decimal point (fractional seconds for time/timestamp); NULL where not applicable. |
| 10 | `NUM_PREC_RADIX` | `Smallint` | 10 (decimal digits) or 2 (bits); NULL where not applicable. |
| 11 | `NULLABLE` | `Smallint` not NULL | `SQL_NO_NULLS` 0, `SQL_NULLABLE` 1, or `SQL_NULLABLE_UNKNOWN` 2. |
| 12 | `REMARKS` | `Varchar` | A description of the column. |
| 13 | `COLUMN_DEF` | `Varchar` | The default value; NULL when there is none. |
| 14 | `SQL_DATA_TYPE` | `Smallint` not NULL | Nonconcise type (`SQL_DATETIME`/`SQL_INTERVAL` for datetime/interval); same as `DATA_TYPE` otherwise. |
| 15 | `SQL_DATETIME_SUB` | `Smallint` | Datetime/interval subtype; NULL otherwise. |
| 16 | `CHAR_OCTET_LENGTH` | `Integer` | Maximum bytes for character/binary types; NULL otherwise. |
| 17 | `ORDINAL_POSITION` | `Integer` not NULL | 1-based position in the table. |
| 18 | `IS_NULLABLE` | `Varchar` | `"NO"`, `"YES"`, or an empty string when unknown. |

A driver may define additional columns beyond column 18. Rows are ordered by
`TABLE_CAT`, `TABLE_SCHEM`, `TABLE_NAME`, and `ORDINAL_POSITION`.

The capture shows SQL Server returning **19** columns: the 18 reference columns
plus `SS_DATA_TYPE` (`SQL_TINYINT`, nullable). The reference explicitly permits
driver-defined columns past 18, so this is not a conflict. The host installs
the **18 reference columns** (the coder's contract); the extra SQL Server
column is reference-only and never matched. SQL Server returns `TABLE_CAT`,
`TABLE_SCHEM`, `TABLE_NAME`, `COLUMN_NAME`, `TYPE_NAME`, and `COLUMN_DEF` as
`SQL_WVARCHAR` where the reference says `Varchar`; wide character types are in
the same character family, so this is not a conflict.

### Filter semantics (reference-derived)

- With effective `SQL_ATTR_METADATA_ID = SQL_FALSE` (the default),
  `CatalogName` is a value argument, not a pattern; it is treated literally
  (and an empty string means tables that have no catalog).
- `SchemaName`, `TableName`, and `ColumnName` are pattern value arguments.
  - A **null pointer** does not constrain the search; it is equivalent to `%`.
  - A **valid pointer to a zero-length string** matches only the empty string,
    so it normally returns no rows.
  - `_` matches one character and `%` matches zero or more. The escape
    character comes from `SQL_SEARCH_PATTERN_ESCAPE` and is not captured in
    this slice.
- `SQL_ATTR_METADATA_ID` is implemented at statement and connection scope
  (phase 5; `docs/test-specs/phase-5/sql-attributes.md`). The baseline never
  sets it, so the captured scenarios run with the effective `SQL_FALSE` default
  above. Under effective `SQL_TRUE` (statement setting, else connection
  setting, else `SQL_FALSE`), all four name arguments are identifiers: a null
  pointer is `HY009` (`CatalogName` included because `SQL_CATALOG_NAME` returns
  `"Y"`), nondelimited text has trailing spaces removed and is folded to
  uppercase with case-insensitive matching, a `"`-delimited string is literal
  between the delimiters, and `%`/`_` are literal characters. The identifier
  scenarios are the phase-5 catalog table (`columns_metadata_id_true_*`) — no
  new capture.
- Every scenario leaves `CatalogName` and `SchemaName` NULL. The host forwards
  them verbatim and the backend applies them; non-null catalog/schema rows are
  server-specific and would never be matched, so no scenario varies them.

### Implementation approach (the coder's contract)

- **Wire request.** Add a `get_columns` request carrying `connection_id`,
  `statement_id`, and `catalog`, `schema`, `table`, `column` as **optional
  strings**, plus `max_rows = PAGE_SIZE` (500). Proto3 field presence is the
  NULL-vs-empty distinction: an unset field is the null pointer, a set field is
  the text (including a zero-length string). The envelope request entry is
  `get_columns = 25` (after `get_tables = 24`). The backend filters its own
  column catalog and answers with the existing `OperationResponse`
  `Result`/`Page` shape (18 columns; rows ordered by `TABLE_CAT`,
  `TABLE_SCHEM`, `TABLE_NAME`, `ORDINAL_POSITION`).
- **Follow-up pages.** Reuse the existing `fetch` request, keyed by
  `(connection_id, statement_id)`, exactly as a query or `SQLTables` result
  page is fetched.
- **Host.** Validate the statement handle and connection state, forward the
  four filters verbatim (no host-side wildcard matching), install the returned
  `Result`/`Page` on the statement and open a cursor, and **clear any prepared
  state** (the capture's `SQLExecute` after a catalog call is `HY010`).
  Subsequent catalog calls read the installed IRD/page through the existing
  metadata and fetch paths.
- **Errors.** A transport failure is `08S01` with the sidecar shut down, per
  the existing data-path rule. An already-open cursor is `SQL_ERROR`/`24000`
  and the open cursor is not replaced or closed. A stale/disconnected statement
  is `SQL_INVALID_HANDLE`.
- **Sample rows.** The mock sidecar and the CSV samples expose
  `customers` (`customer_id`, `name`, `country`, `created_at`, `credit_limit`,
  `active`, `rating`) and `orders` (`order_id`, `customer_id`, `revenue`,
  `order_ts`, `discount_rate`, `quantity`, `paid`) with the SQL types their
  model defines (integer, nvarchar/varchar, timestamp, decimal, bit, double
  precision). Values are pinned by their own tests, not by this fixture.

### Type-name parity with SQLGetTypeInfo

`TYPE_NAME` is data-source-dependent and driver-defined (see the reference
digest below), but it must name the same seven types the host `SQLGetTypeInfo`
publishes, because applications match the two result sets by exact `TYPE_NAME`
(Power BI does). The invariant is: **every `SQLColumns` row's `TYPE_NAME`
resolves to a `SQLGetTypeInfo` row whose `SEARCHABLE` is 2 or 3.** The canonical
set, the side changed, the rationale, and the parity tests are recorded in
`docs/test-specs/phase-4/sql-get-type-info.md` ("Type-name parity with
SQLColumns"). In short: the mock's `type_name` and the Java `ColumnCatalog`'s
`typeName` publish `integer`, `nvarchar`, and `double precision` where they
previously published `int`, `wvarchar`, and `double`; `bit`, `decimal`,
`varchar`, and `timestamp` already agree. The host catalog is unchanged and no
capture changes.

`SQLColumns.TYPE_NAME` (column 6, Varchar not NULL), verbatim from
[SQLColumns function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolumns-function?view=sql-server-ver17):

> Data source-dependent data type name; for example, "CHAR", "VARCHAR",
> "MONEY", "LONG VARBINAR", or "CHAR ( ) FOR BIT DATA".

### Capture helper

`tools/sqlserver-baseline/Scenarios/ColumnsScenarios.cs` (`Scenarios.Columns`)
is appended to `Catalog.All` after `Scenarios.Tables`, keeping the checked-in
JSON insertion-only. `ScenarioContext.GetColumns` records each filter's kind in
the step args:

- `catalog`/`schema`/`table`/`column`: `"null"`, `"nts"`, or `"explicit"`.
- `<name>Text`: the ANSI text for the non-null kinds (an empty string is
  recorded as `""`, distinct from a null pointer).
- `<name>Length`: the character count for the `"explicit"` kind only.

On success the helper reads the result set with
`SQLNumResultCols`/`SQLDescribeCol`/`SQLFetch`/`SQLGetData` in the `Run`
customize hook, outside the recorded steps. It stores `columnCount`, the
returned column definitions, the total `rowCount`, and the rows for the sample
catalog's `customers`/`orders` with the 18 reference fields (`tableCat`,
`tableSchem`, `tableName`, `columnName`, `dataType`, `typeName`, `columnSize`,
`bufferLength`, `decimalDigits`, `numPrecRadix`, `nullable`, `remarks`,
`columnDef`, `sqlDataType`, `sqlDatetimeSub`, `charOctetLength`,
`ordinalPosition`, `isNullable`). Those values are reference-only and never
matched. Scenarios that exercise the cursor pass `readResult: false`.

## Scenarios

All scenarios live in `tools/sqlserver-baseline/Scenarios/ColumnsScenarios.cs`
(`Scenarios.Columns`).

- `sql_columns_all` — connected statement, all four filters null: the full
  column list.
- `sql_columns_table` — `TableName` `"customers"` (`SQL_NTS`), others null: the
  table's columns.
- `sql_columns_table_wildcard` — `TableName` `"c%"`: prefix wildcard matching
  (`%` == null is already `sql_columns_all`).
- `sql_columns_column` — `TableName` `"customers"` plus `ColumnName` `"name"`:
  one column.
- `sql_columns_column_wildcard` — `TableName` `"customers"` plus `ColumnName`
  `"%e%"`: infix wildcard matching.
- `sql_columns_no_match` — `TableName` `"no_such_table_xyz"`: a successful,
  empty result set.
- `sql_columns_null_vs_empty` — `TableName` `""`, then `ColumnName` `""`
  (others null), with `SQLCloseCursor` between calls; the null side is
  `sql_columns_all`.
- `sql_columns_open_cursor` — `SQLExecDirect` a SELECT (cursor open, no fetch),
  then call: invalid cursor state.
- `sql_columns_after_prepare` — prepare a SELECT, call, `SQLCloseCursor`,
  `SQLExecute`: shows the prepared state was cleared.
- `sql_columns_then_metadata` — call (cursor left untouched), then
  `SQLNumResultCols` and `SQLDescribeCol` on the 18 reference columns.
- `sql_columns_then_fetch` — call (cursor left untouched), then `SQLFetch` and
  `SQLGetData` for column 1.
- `sql_columns_null_handle` — `SQLColumns(NULL, ...)`: DM-screened.

There is deliberately **no before-connect scenario**: a statement handle cannot
exist on an allocated-but-unconnected connection (`SQLAllocHandle(STMT)` is
`08003`, captured by `alloc_stmt_on_allocated_connection`). There is also no
after-disconnect scenario: `SQLDisconnect` invalidates the connection's
statements (D1) uniformly, already pinned by the other statement scenarios; the
host applies the same rule to `SQLColumns`.

## Expected outcomes

Captured from the SQL Server ODBC driver through the Windows Driver Manager.
`Match` is the fixture's matcher policy; `result` is never matched.

| Scenario | Call | Return | SQLSTATE | Match | Classification |
|---|---|---|---|---|---|
| `sql_columns_all` | `SQLColumns` | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_columns_table` | `SQLColumns` | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_columns_table_wildcard` | `SQLColumns` | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_columns_column` | `SQLColumns` | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_columns_column_wildcard` | `SQLColumns` | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_columns_no_match` | `SQLColumns` | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_columns_null_vs_empty` | `SQLColumns` (empty table) | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLCloseCursor` (setup) | `SQL_SUCCESS` | — | (setup, skipped) | |
| | `SQLColumns` (empty column) | `SQL_SUCCESS` | — | return | |
| `sql_columns_open_cursor` | `SQLExecDirect` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLColumns` | `SQL_ERROR` | `24000` | return, sql_state | |
| `sql_columns_after_prepare` | `SQLPrepare` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLColumns` | `SQL_SUCCESS` | — | return | |
| | `SQLCloseCursor` | `SQL_SUCCESS` | — | return | |
| | `SQLExecute` | `SQL_ERROR` | `HY010` | return, sql_state | |
| `sql_columns_then_metadata` | `SQLColumns` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLNumResultCols` | `SQL_SUCCESS` | — | return | |
| | `SQLDescribeCol` 1–18 | `SQL_SUCCESS` | — | return | |
| `sql_columns_then_fetch` | `SQLColumns` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLFetch` | `SQL_SUCCESS` | — | return | |
| | `SQLGetData` col 1 | `SQL_SUCCESS` | — | return | |
| `sql_columns_null_handle` | `SQLColumns(NULL, ...)` | `SQL_INVALID_HANDLE` | — | return | flex / dm |

Captured values recorded for reference only (never matched):

| Scenario | Captured result |
|---|---|
| `sql_columns_all` | 19 columns (18 reference + `SS_DATA_TYPE`); 9567 rows; kept 14 rows: the 7 `customers` columns and 7 `orders` columns, catalog `flex_odbc_test`, schema `dbo`, all `IS_NULLABLE = NO` |
| `sql_columns_table` | 19 columns; 7 rows (all `customers` columns) |
| `sql_columns_table_wildcard` | 19 columns; 318 rows (system catalog tables/views whose names start with `c` also match); kept only the `customers` columns |
| `sql_columns_column` | 19 columns; 1 row (`customers.name`) |
| `sql_columns_column_wildcard` | 19 columns; 5 rows (`customer_id`, `name`, `created_at`, `credit_limit`, `active` contain `e`) |
| `sql_columns_no_match` | 19 columns; 0 rows |
| `sql_columns_null_vs_empty` | empty `TableName`: 0 rows; empty `ColumnName`: 0 rows |
| `sql_columns_open_cursor` | `[Microsoft][ODBC SQL Server Driver]Invalid cursor state` (origin: driver) |
| `sql_columns_after_prepare` | `SQLColumns` `SQL_SUCCESS`, then `SQLExecute` `[Microsoft][ODBC SQL Server Driver]Function sequence error` (`HY010`, origin recorded as driver; not matched) |
| `sql_columns_then_metadata` | `SQLNumResultCols` 19; `SQLDescribeCol` 1–18 all `SQL_SUCCESS` |
| `sql_columns_then_fetch` | first row column 1 is `flex_odbc_test` |
| `sql_columns_null_handle` | `SQL_INVALID_HANDLE`, origin `dm` |

## Reference-derived rules

- **Syntax.** `SQLRETURN SQLColumns(SQLHSTMT StatementHandle,
  SQLCHAR *CatalogName, SQLSMALLINT NameLength1, SQLCHAR *SchemaName,
  SQLSMALLINT NameLength2, SQLCHAR *TableName, SQLSMALLINT NameLength3,
  SQLCHAR *ColumnName, SQLSMALLINT NameLength4)`.
- **Return codes.** `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
  `SQL_INVALID_HANDLE`.
- **Result set.** A standard result set on the statement, the 18 reference
  columns, ordered by `TABLE_CAT`, `TABLE_SCHEM`, `TABLE_NAME`,
  `ORDINAL_POSITION`. It opens a cursor read with
  `SQLFetch`/`SQLGetData`/`SQLBindCol`, and `SQLNumResultCols`/
  `SQLDescribeCol`/`SQLColAttribute` describe it. It covers every item type
  `SQLTables` returns (base tables, views, synonyms, system tables).
- **Filters.** See "Filter semantics" above. The host forwards the arguments
  verbatim and the backend applies the literal/pattern matching.
- **Cursor state.** If a cursor is already open on the statement, the call is
  `SQL_ERROR`/`24000`; the capture shows the SQL Server driver returns it (not
  the DM) and the open cursor is not replaced or closed.
- **Prepared state.** A catalog call replaces the statement's query state. The
  capture shows `SQLExecute` after `SQLColumns` is `SQL_ERROR`/`HY010`; the host
  clears the prepared state when it installs the catalog result. This matches
  `get_type_info_after_prepare` and `sql_tables_after_prepare`.
- **Invalid handles.** A null/bogus statement handle is
  `SQL_INVALID_HANDLE` (DM-screened). `SQLDisconnect` invalidates the
  connection's statements (D1), so a call afterwards is also
  `SQL_INVALID_HANDLE` (uniform statement rule, not separately captured here).
- **Diagnostics.** The reference lists `01000`, `08S01`, `24000`, `40001`,
  `40003`, `HY000`, `HY001`, `HY008`, `HY009`, `HY010`, `HY013`, `HY090`,
  `HY117`, `HYC00`, `HYT00`, `HYT01`, `IM001`, `IM017`, and `IM018`. This slice
  exercises the cursor (`24000`), sequence (`HY010`), and handle paths.
  `HY090` (a negative length other than `SQL_NTS`) is DM-screened; `HY009` is
  reachable under effective `SQL_ATTR_METADATA_ID = SQL_TRUE` (phase-5 catalog
  scenarios) but the baseline leaves the attribute at its `SQL_FALSE` default;
  `HYC00` (unsupported patterns/catalogs) is not exercised because the backend
  applies the filters itself.
- **ANSI only.** The result set is read through the ANSI entrypoints; wide
  (`SQL...W`) forms are Phase 5.

## Malformed reply (host hardening)

The backend owns the catalog, so the host must validate the reply shape before
installing it. This section is a **host protocol invariant**, not a SQL Server
behavior: it adds no baseline scenario and needs no capture. The reference
defines no SQLSTATE for a malformed backend message; its general-error `HY000`
covers the host's decision, and the diagnostic text describes the cause. It
pins the fix for the open `docs/archive/deferred.md` item "Catalog reply hardening and
fetch-continuation coverage".

### Reference digest (verbatim)

From [SQLColumns function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolumns-function?view=sql-server-ver17):

- **Returns.** SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.
- **Diagnostics — `HY000`:**

| SQLSTATE | Error | Description |
| --- | --- | --- |
| `HY000` | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |

The rest of that diagnostics table is summarized under "Reference-derived
rules"; no listed state describes a backend reply shape, so the reply-shape
rule is host-owned.

### Rules

- A reply with status `SUCCESS` or `SUCCESS_WITH_INFO` and **no `Result`**
  (column metadata) is `SQL_ERROR`/`HY000` with a diagnostic; it must **not** be
  installed as a zero-column cursor.
- The call discards the statement's prior query/result state before the
  request, so the statement is left **idle** after the error; a following
  `SQLFetch` or `SQLNumResultCols` is `SQL_ERROR`/`HY010`, and a prior prepared
  state is not restored.
- A successful reply carrying a `Result` but **no `Page`** is a valid empty
  first page: the cursor opens with the `Result` columns and zero rows
  (unchanged).
- A well-formed successful reply (`Result` + `Page`) is unchanged.
- An `ERROR` status keeps the existing reply mapping; only a *successful*
  status with no `Result` is the malformed case.
- The same rule applies to every sidecar-backed catalog handler that installs
  `OperationResponse.result`: `get_tables`, `get_columns`, `get_primary_keys`,
  `get_foreign_keys`, `get_statistics`, `get_special_columns`,
  `get_procedures`, `get_procedure_columns`, `get_table_privileges`, and
  `get_column_privileges`.

### Host conformance cases

One line per case. These live in the SDK conformance tier against the mock,
not in the function-baseline replay fixture; the mock needs a mode that answers
the catalog request with a successful operation that omits `Result` (the coder
names the knob).

- `columns_success_without_result_is_hy000` — `SUCCESS` reply with no `Result`: `SQLColumns` is `SQL_ERROR`, `SQLGetDiagRec` reports `HY000`, and no zero-column cursor opens.
- `columns_success_with_info_without_result_is_hy000` — the same with status `SUCCESS_WITH_INFO`: still `SQL_ERROR`/`HY000`, not `SQL_SUCCESS_WITH_INFO`.
- `columns_malformed_reply_leaves_statement_idle` — after the malformed success, `SQLFetch` and `SQLNumResultCols` are each `SQL_ERROR`/`HY010`.
- `columns_malformed_reply_from_prepared_state` — prepare a SELECT, then receive the malformed success: `SQLExecute`, `SQLFetch`, and `SQLNumResultCols` are each `SQL_ERROR`/`HY010` (the prior state is not restored).
- `columns_result_without_page_is_empty_cursor` — `SUCCESS` with the eighteen-column `Result` and no `Page`: `SQL_SUCCESS`, `SQLNumResultCols` 18, `SQLFetch` `SQL_NO_DATA`.
- `columns_well_formed_reply_unchanged` — the existing `statement_columns` success path stays green.

| Case | Reply | Expected return | SQLSTATE | After |
|---|---|---|---|---|
| `columns_success_without_result_is_hy000` | `SUCCESS`, no `Result` | `SQL_ERROR` | `HY000` | no cursor; diagnostic posted |
| `columns_success_with_info_without_result_is_hy000` | `SUCCESS_WITH_INFO`, no `Result` | `SQL_ERROR` | `HY000` | no cursor; diagnostic posted |
| `columns_malformed_reply_leaves_statement_idle` | `SUCCESS`, no `Result`, then `SQLFetch`/`SQLNumResultCols` | `SQL_ERROR` | `HY010` | statement idle |
| `columns_malformed_reply_from_prepared_state` | prepared, then `SUCCESS`, no `Result`, then `SQLExecute`/`SQLFetch`/`SQLNumResultCols` | `SQL_ERROR` | `HY010` | prepared state not restored |
| `columns_result_without_page_is_empty_cursor` | `SUCCESS`, `Result`, no `Page` | `SQL_SUCCESS` | — | cursor open, 18 columns, 0 rows; `SQLFetch` `SQL_NO_DATA` |
| `columns_well_formed_reply_unchanged` | `SUCCESS`, `Result` + `Page` | `SQL_SUCCESS` | — | unchanged |

Replay / portability: host-only `flex` / `portable` behavior exercised by the
SDK conformance tier; no baseline scenario, no `PENDING_REPLAY` entry, and no
golden-list change.

## Replay plan

- **`DriverApi` surface.** Add a `columns(statement, catalog, schema, table,
  column)` method named after the entrypoint (`SQLColumns` → `columns`), each
  filter represented so a null pointer, a NUL-terminated buffer, and an
  explicit length can be passed. The runner decodes the step args
  `catalog`/`schema`/`table`/`column` (`"null"`/`"nts"`/`"explicit"`), the
  corresponding `*Text`, and `*Length`, reusing the existing `FilterArg`
  decoding that `SQLTables` uses.
- **Call decoding.** The handle is `"stmt"`/`"null"`; a null handle goes to the
  driver and returns `SQL_INVALID_HANDLE`. No result summary is needed: the
  fixture matches only `return`/`sql_state`, and the recorded `result` is
  reference-only. Later metadata/fetch steps read the cursor through the
  existing methods.
- **Registry.** `"SQLColumns"` is added to `KNOWN_CALLS` in
  `test-harness/src/function_baseline_replay.rs` and is deliberately **not** in
  `SUPPORTED_CALLS` in the fixture commit. When the entrypoint lands, add it to
  `SUPPORTED_CALLS` with an `execute_step` arm.
- **`PENDING_REPLAY`.** No explicit entries are added. The eleven flex/portable
  scenarios are auto-pending on the missing replay mapping (the
  `classify_scenario` reason); `sql_columns_null_handle` is flex/dm and never
  replays. The harness tests stay green.
- **Golden list.** When the mapping lands and the eleven scenarios go green,
  add them to `replayable_scenarios_are_the_expected_set` in
  `test-harness/src/function_baseline_replay.rs` in the same commit; that test
  deliberately fails until the new replayable set is acknowledged.
- **Assertions.** `step_matches`; `match` is `["return"]` for every successful
  call and `["return", "sql_state"]` for the `24000` and `HY010` errors. No
  `result` field is matched. The `SQLCloseCursor` step between the catalog calls
  in `sql_columns_null_vs_empty` is `role: "setup"` (state reproduction), so the
  matcher skips it.
- **Value policy.** The fixtures never pin a row value or column size. The mock
  and CSV samples expose `customers`/`orders` with their own column metadata;
  their test layers pin those rows and types. `TYPE_NAME` must equal the
  `SQLGetTypeInfo` name (see "Type-name parity with SQLGetTypeInfo").

Per-scenario replay outcome:

| Scenario | Now | After `SQLColumns` lands |
|---|---|---|
| `sql_columns_all` | pending (no mapping) | green (`SQL_SUCCESS`) |
| `sql_columns_table` | pending | green |
| `sql_columns_table_wildcard` | pending | green |
| `sql_columns_column` | pending | green |
| `sql_columns_column_wildcard` | pending | green |
| `sql_columns_no_match` | pending | green (successful empty result) |
| `sql_columns_null_vs_empty` | pending | green (two calls + setup close) |
| `sql_columns_open_cursor` | pending | green (`SQL_ERROR`/`24000`) |
| `sql_columns_after_prepare` | pending | green (`SQLExecute` `HY010`) |
| `sql_columns_then_metadata` | pending | green (metadata reads the catalog IRD) |
| `sql_columns_then_fetch` | pending | green (fetch/get-data read the catalog page) |
| `sql_columns_null_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |

## Conflicts / pending

- **SQL Server returns a 19th column.** `SS_DATA_TYPE` (`SQL_TINYINT`,
  nullable) is a driver-defined column past the reference's 18. The reference
  permits additional columns after `IS_NULLABLE`, so this is not a conflict; the
  host installs the 18 reference columns and the extra is never matched.
- **SQL Server returns wide character columns.** `TABLE_CAT`, `TABLE_SCHEM`,
  `TABLE_NAME`, `COLUMN_NAME`, `TYPE_NAME`, and `COLUMN_DEF` are `SQL_WVARCHAR`
  where the reference says `Varchar`. This is the same character family and the
  reference permits driver-defined metadata; it is not a capture/reference
  conflict.
- **Captured rows are not portable.** SQL Server returns its own catalog
  (`flex_odbc_test`), schema (`dbo`), system catalog views, and 9567 unfiltered
  rows. The helper keeps only the sample catalog's `customers`/`orders` columns
  and records the total row count; none of it is matched.
- **Wildcard matching is backend-owned.** `TableName` `"c%"` matches SQL
  Server's system views as well as `customers`, so the captured row count is
  large. The backend applies its own pattern matching to its own catalog; the
  capture pins only `SQL_SUCCESS`.
- **Empty pattern vs null pointer.** The reference defines a valid zero-length
  pattern as matching only the empty string; the capture confirms zero rows for
  empty `TableName` and empty `ColumnName`. This is a deliberate
  NULL-vs-empty distinction in the `get_columns` optional fields.
- **`HY090` is DM-screened.** A negative name length other than `SQL_NTS` is
  rejected by the Driver Manager before the driver; no scenario captures it.
  `HY009` belongs to effective `SQL_ATTR_METADATA_ID = SQL_TRUE` (phase-5
  catalog scenarios); the captured baseline leaves the attribute at its
  `SQL_FALSE` default. `HYC00` is not exercised because the backend applies
  the filters itself.
- **No before-connect or after-disconnect scenarios.** A statement cannot be
  allocated before connect, and disconnect invalidates statements uniformly
  (D1); see "Scenarios". Not a reference gap.
- **`get_columns = 25` is the coder's wire contract.** It is an implementation
  decision (after `get_tables = 24`), not a reference rule; the fixture pins
  only the ODBC-visible behavior.
