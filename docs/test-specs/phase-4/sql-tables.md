# SQLTables (Phase 4)

## Reference

- [SQLTables function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqltables-function?view=sql-server-ver17)
  — syntax, the four filters (`CatalogName`/`NameLength1`,
  `SchemaName`/`NameLength2`, `TableName`/`NameLength3`,
  `TableType`/`NameLength4`), return codes, diagnostics, the five-column result
  set, the `SQL_ALL_CATALOGS`/`SQL_ALL_SCHEMAS`/`SQL_ALL_TABLE_TYPES`
  enumeration special cases, and the ordering rule.
- [Arguments in Catalog Functions](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/arguments-in-catalog-functions?view=sql-server-ver17)
  — `SQLTables` takes pattern value arguments for catalog/schema/table and a
  value list for `TableType` when `SQL_ATTR_METADATA_ID` is `SQL_FALSE` (the
  default), and identifier arguments for catalog/schema/table when it is
  `SQL_TRUE` (`TableType` stays a value list in both modes).
- [Pattern Value Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/pattern-value-arguments?view=sql-server-ver17)
  — `_` is one character, `%` is zero or more, the escape character is
  driver-specific, a null pointer is unconstrained (equivalent to `%`), and a
  valid zero-length pattern matches only the empty string.
- [Value List Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/value-list-arguments?view=sql-server-ver17)
  — `TableType` is comma-separated, nullable, and a null pointer is the same as
  `SQL_ALL_TABLE_TYPES`.
- [SQLColumns function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolumns-function?view=sql-server-ver17)
  — context for the next slice; not covered here.
- `um/sql.h` and `um/sqlext.h` (Windows SDK 10.0.26100.0) — `SQL_NTS` (-3),
  `SQL_ALL_CATALOGS`, `SQL_ALL_SCHEMAS`, `SQL_ALL_TABLE_TYPES`, and the ANSI
  entrypoint signature.

ANSI `SQLTables` only. `SQLTablesW` is Phase 5 and out of scope.

## Reference digest

Verbatim from the `SQLTables` function page and the Pattern Value Arguments page
above (fetched once, 2026-12-15). Do not paraphrase.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING, SQL\_ERROR, or
SQL\_INVALID\_HANDLE.

### SQLSTATE

When **SQLTables** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an associated
SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType*
of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The following table
lists the SQLSTATE values typically returned by **SQLTables** and explains each
one in the context of this function; the notation "(DM)" precedes the
descriptions of SQLSTATEs returned by the Driver Manager. The return code
associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL\_NO\_DATA and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL\_NO\_DATA. A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back because of a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | The SQL\_ATTR\_METADATA\_ID statement attribute was set to SQL\_TRUE, the *CatalogName* argument was a null pointer, and the SQL\_CATALOG\_NAME *InfoType* returns that catalog names are supported. (DM) The SQL\_ATTR\_METADATA\_ID statement attribute was set to SQL\_TRUE, and the *SchemaName* or *TableName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when SQLTables was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the length arguments was less than 0 but not equal to SQL\_NTS. The value of one of the name length arguments exceeded the maximum length value for the corresponding name. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A catalog was specified, and the driver or data source does not support catalogs. A schema was specified, and the driver or data source does not support schemas. A string search pattern was specified for the catalog name, table schema, or table name, and the data source does not support search patterns for one or more of those arguments. The combination of the current settings of the SQL\_ATTR\_CONCURRENCY and SQL\_ATTR\_CURSOR\_TYPE statement attributes was not supported by the driver or data source. The SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_VARIABLE, and the SQL\_ATTR\_CURSOR\_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the requested result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Argument rules

*CatalogName* [Input] Catalog name. The *CatalogName* argument accepts search
patterns if the SQL\_ODBC\_VERSION environment attribute is SQL\_OV\_ODBC3; it
does not accept search patterns if SQL\_OV\_ODBC2 is set. If a driver supports
catalogs for some tables but not for others, such as when a driver retrieves
data from different DBMSs, an empty string ("") indicates those tables that do
not have catalogs.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*CatalogName* is treated as an identifier and its case is not significant. If it
is SQL\_FALSE, *CatalogName* is a pattern value argument; it is treated
literally, and its case is significant. For more information, see [Arguments in
Catalog Functions](../develop-app/arguments-in-catalog-functions).

*NameLength1* [Input] Length in characters of \**CatalogName*.

*SchemaName* [Input] String search pattern for schema names. If a driver
supports schemas for some tables but not for others, such as when a driver
retrieves data from different DBMSs, an empty string ("") indicates those tables
that do not have schemas.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*SchemaName* is treated as an identifier and its case is not significant. If it
is SQL\_FALSE, *SchemaName* is a pattern value argument; it is treated
literally, and its case is significant.

*NameLength2* [Input] Length in characters of \**SchemaName*.

*TableName* [Input] String search pattern for table names.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*TableName* is treated as an identifier and its case is not significant. If it
is SQL\_FALSE, *TableName* is a pattern value argument; it is treated literally,
and its case is significant.

*NameLength3* [Input] Length in characters of \**TableName*.

*TableType* [Input] List of table types to match.

Notice that the SQL\_ATTR\_METADATA\_ID statement attribute has no effect upon
the *TableType* argument. *TableType* is a value list argument, regardless of
the setting of SQL\_ATTR\_METADATA\_ID.

*NameLength4* [Input] Length in characters of \**TableType*.

### Zero-length pattern

Verbatim from [Pattern Value
Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/pattern-value-arguments?view=sql-server-ver17):

> Passing a null pointer to a search pattern argument does not constrain the
> search for that argument; that is, a null pointer and the search pattern %
> (any characters) are equivalent. However, a zero-length search pattern - that
> is, a valid pointer to a string of length zero - matches only the empty string
> ("").

### Enumeration special semantics

Verbatim from the `SQLTables` Comments section:

> To support enumeration of catalogs, schemas, and table types, the following
> special semantics are defined for the *CatalogName*, *SchemaName*,
> *TableName*, and *TableType* arguments of **SQLTables**:
>
> - If *CatalogName* is SQL\_ALL\_CATALOGS and *SchemaName* and *TableName* are
>   empty strings, the result set contains a list of valid catalogs for the data
>   source. (All columns except the TABLE\_CAT column contain NULLs.)
> - If *SchemaName* is SQL\_ALL\_SCHEMAS and *CatalogName* and *TableName* are
>   empty strings, the result set contains a list of valid schemas for the data
>   source. (All columns except the TABLE\_SCHEM column contain NULLs.)
> - If *TableType* is SQL\_ALL\_TABLE\_TYPES and *CatalogName*, *SchemaName*, and
>   *TableName* are empty strings, the result set contains a list of valid table
>   types for the data source. (All columns except the TABLE\_TYPE column
>   contain NULLs.)

The page defines no schema-level enumeration form keyed on an **empty-string**
`SchemaName`; only `SQL_ALL_SCHEMAS` enumerates schemas, and it requires the
catalog and table arguments to be empty strings. The empty-string argument rule
above ("those tables that do not have schemas") together with the zero-length
pattern rule is why SQL Server returns 0 rows for the shapes this slice adds.

## Scope of this slice

`SQLTables` is **sidecar-backed**, unlike `SQLGetTypeInfo`: the backend owns the
table catalog, the host forwards the four filters, and the backend returns the
rows. The SQL Server capture is the oracle only for the call's **shape**:
return codes, `SQLSTATE`s, filter/wildcard behavior, sequence rules, and the
result-set columns. The captured row values (the SQL Server schema, its system
catalog views, `TABLE_CAT = flex_odbc_test`, and so on) are **backend-specific
and reference-only**; no scenario matches `result`. The mock sidecar and the
Java H2 sample expose `customers` and `orders` as `TABLE`, and their own
host-only/mock and sample tests pin the rows they return; the Rust and C# CSV
samples declare `SQLTables` unimplemented (`HYC00`).

### Result-set columns (reference)

| # | Name | Data type | Comments |
|---|---|---|---|
| 1 | `TABLE_CAT` | `Varchar` | Catalog name; NULL if not applicable. |
| 2 | `TABLE_SCHEM` | `Varchar` | Schema name; NULL if not applicable. |
| 3 | `TABLE_NAME` | `Varchar` | Table name. |
| 4 | `TABLE_TYPE` | `Varchar` | `TABLE`, `VIEW`, `SYSTEM TABLE`, `GLOBAL TEMPORARY`, `LOCAL TEMPORARY`, `ALIAS`, `SYNONYM`, or a data-source-specific name. |
| 5 | `REMARKS` | `Varchar` | A description of the table. |

A driver may define additional columns beyond column 5. Rows are ordered by
`TABLE_TYPE`, `TABLE_CAT`, `TABLE_SCHEM`, and `TABLE_NAME`.

The capture shows SQL Server returning 5 columns: `TABLE_CAT`, `TABLE_SCHEM`,
and `TABLE_NAME` as `SQL_WVARCHAR(128)` (nullable), and `TABLE_TYPE`/
`REMARKS` as `SQL_VARCHAR(32)`/`SQL_VARCHAR(254)` (nullable). The reference
says `Varchar`; wide character types are in the same character family, so this
is not a conflict.

### Filter semantics (reference-derived)

- With effective `SQL_ATTR_METADATA_ID = SQL_FALSE` (the default),
  `CatalogName`, `SchemaName`, and `TableName` are pattern value arguments.
  - A **null pointer** does not constrain the search; it is equivalent to `%`.
  - A **valid pointer to a zero-length string** matches only the empty string,
    so it normally returns no rows. The one deliberate exception is the
    sample backends' schema-level enumeration, described below.
  - `_` matches one character and `%` matches zero or more. Wildcards in a
    catalog name are accepted under `SQL_OV_ODBC3` (the environment in every
    scenario). The escape character comes from `SQL_SEARCH_PATTERN_ESCAPE` and
    is not captured in this slice.
- `TableType` is a value list. A **null pointer** is equivalent to
  `SQL_ALL_TABLE_TYPES` (all types). A non-empty value is a comma-separated
  list, optionally single-quoted (`'TABLE'`, `TABLE, VIEW`). An **empty
  string** is not defined as a value list by the reference; the capture records
  SQL Server returning `SQL_SUCCESS` with zero rows.
- `SQL_ATTR_METADATA_ID` is implemented at statement and connection scope
  (phase 5; `docs/test-specs/phase-5/sql-attributes.md`). The baseline never
  sets it, so the captured scenarios run with the effective `SQL_FALSE` default
  above. Under effective `SQL_TRUE` (sidecar resolves the statement setting,
  else the connection setting, else `SQL_FALSE`), `CatalogName`, `SchemaName`,
  and `TableName` are identifier arguments: a null pointer is `HY009`
  (`CatalogName` included because `SQL_CATALOG_NAME` returns `"Y"`), nondelimited
  text has trailing spaces removed and is folded to uppercase with
  case-insensitive matching, a `"`-delimited string is literal between the
  delimiters, `%`/`_` are literal characters, and `TableType` remains an
  unaffected value list. Under `SQL_TRUE`, `SQL_ALL_CATALOGS`/`SQL_ALL_SCHEMAS`
  are literal `%` (no enumeration); the architect confirmed this resolution on
  2026-12-24 (evidence in `docs/test-specs/phase-5/sql-attributes.md`), and the
  sample schema-level enumeration applies only under `SQL_FALSE`. The scenarios
  are the phase-5 catalog table (`tables_metadata_id_true_*`) — no new capture.
- The `SQL_ALL_CATALOGS` catalog form is in scope: `sql_tables_all_catalogs`
  calls `("%", "", "", "")` and captures the catalog list. The sample backends'
  schema-level enumeration (below) is a documented divergence, not the
  reference form. `SQL_ALL_SCHEMAS` and `SQL_ALL_TABLE_TYPES` are not captured.

### Schema enumeration (Power BI)

Power BI's connector enumerates each catalog level by passing empty strings for
the deeper levels, exactly as `SQLTables("%", "", "")` enumerates catalogs. The
schema level is `SQLTables(<catalog>, "", "")`.

The reference rule is the literal one: an empty `SchemaName` "indicates those
tables that do not have schemas", and "a zero-length search pattern ... matches
only the empty string ("")." SQL Server therefore returns **0 rows** for
`(flex_odbc_test, "", "", null)` and for `(flex_odbc_test, "", null, null)`.
The capture `sql_tables_empty_schema_empty_table` pins the 0-row result
reference-only.

**Driver decision (documented divergence).** The flex-odbc sample backends
treat `SchemaName = ""` **together with** `TableName = ""` under a concrete
catalog as the catalog-scoped schema-list enumeration, mirroring
`SQL_ALL_CATALOGS` one level down. The call returns one row per distinct schema
of the matched catalog:

- `TABLE_CAT` is the matched catalog (`flex_odbc_test`);
- `TABLE_SCHEM` is the schema (`dbo`);
- `TABLE_NAME`, `TABLE_TYPE`, and `REMARKS` are NULL.

So `(flex_odbc_test, "", "", null)` returns exactly
`(flex_odbc_test, dbo, NULL, NULL, NULL)`. This diverges from the reference's
literal zero-length-pattern rule because the Power BI connector requires the
catalog → schema → table hierarchy to resolve (flex-powerbi-connector
required-changes §4.1); it is a named requirement, not a silent change.

**Boundary.** `SchemaName = ""` with a **null** `TableName` keeps the reference
literal: it denotes tables without a schema, so
`(flex_odbc_test, "", null, null)` returns **0 rows** for the sample catalog.

**Precedence.** `("%", "", "")` keeps the `SQL_ALL_CATALOGS` meaning recorded in
the existing scenario: it returns catalog rows, never schema rows.

**Ownership.** The backend owns the semantics; the host forwards the four
filters verbatim (`.claude/rules/odbc-behavior.md`, SQLTables bullet), so there
is no proto, host, or wire change. The mock
(`test-harness/src/bin/mock_sidecar.rs`) and the Java H2 `TableCatalog`
implement the schema enumeration; the Rust and C# CSV samples declare
`SQLTables` unimplemented and return `HYC00`, unchanged.

### Implementation approach (the coder's contract)

- **Wire request.** Add a `get_tables` request carrying `connection_id`,
  `statement_id`, and `catalog`, `schema`, `table`, `table_type` as **optional
  strings**, plus `max_rows = PAGE_SIZE` (500). Proto3 field presence is the
  NULL-vs-empty distinction: an unset field is the null pointer, a set field is
  the text (including a zero-length string). The backend filters its own table
  catalog and answers with the existing `OperationResponse` `Result`/`Page`
  shape (5 columns; rows ordered by `TABLE_TYPE`, `TABLE_CAT`, `TABLE_SCHEM`,
  `TABLE_NAME`).
- **Follow-up pages.** Reuse the existing `fetch` request, keyed by
  `(connection_id, statement_id)`, exactly as a query result page is fetched.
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
- **Sample rows.** The mock sidecar and the CSV samples return `customers` and
  `orders` with `TABLE_TYPE = TABLE` (and whatever catalog/schema values their
  model defines). The mock and the Java H2 `TableCatalog` also answer the
  empty-schema/empty-table shape with the schema row described above; the Rust
  and C# CSV samples keep returning `HYC00` for every `SQLTables` call. Values
  are pinned by their own tests, not by this fixture.

### Capture helper

`tools/sqlserver-baseline/Scenarios/TablesScenarios.cs` (`Scenarios.Tables`) is
appended to `Catalog.All` after `Scenarios.TypeInfo`, keeping the checked-in
JSON insertion-only. `ScenarioContext.GetTables` records each filter's kind in
the step args:

- `catalog`/`schema`/`table`/`tableType`: `"null"`, `"nts"`, or `"explicit"`.
- `<name>Text`: the ANSI text for the non-null kinds (an empty string is
  recorded as `""`, distinct from a null pointer).
- `<name>Length`: the character count for the `"explicit"` kind only.

On success the helper reads the result set with
`SQLNumResultCols`/`SQLDescribeCol`/`SQLFetch`/`SQLGetData` in the `Run`
customize hook, outside the recorded steps. It stores `columnCount`, the five
column definitions, the total `rowCount`, and the rows for the sample catalog's
`customers`/`orders` (with `tableCat`, `tableSchem`, `tableName`, `tableType`,
`remarks`). Those values are reference-only and never matched. Scenarios that
exercise the cursor pass `readResult: false`.

## Scenarios

All scenarios live in `tools/sqlserver-baseline/Scenarios/TablesScenarios.cs`
(`Scenarios.Tables`).

- `sql_tables_all` — connected statement, all four filters null: the full table
  list.
- `sql_tables_exact` — `TableName` `"customers"` (`SQL_NTS`), others null: the
  matching row.
- `sql_tables_wildcard` — `TableName` `"c%"`: prefix wildcard matching (`%` ==
  null is already `sql_tables_all`).
- `sql_tables_no_match` — `TableName` `"no_such_table_xyz"`: a successful,
  empty result set.
- `sql_tables_table_type` — `TableType` `"TABLE"`, then `""`, then `"VIEW"`,
  with `SQLCloseCursor` between calls (each catalog call opens a cursor).
- `sql_tables_null_vs_empty` — `TableName` `""`, then `CatalogName` `""`, then
  `SchemaName` `""` (others null); the null side is `sql_tables_all`.
- `sql_tables_open_cursor` — `SQLExecDirect` a SELECT (cursor open, no fetch),
  then call: invalid cursor state.
- `sql_tables_after_prepare` — prepare a SELECT, call, `SQLCloseCursor`,
  `SQLExecute`: shows the prepared state was cleared.
- `sql_tables_then_metadata` — call (cursor left untouched), then
  `SQLNumResultCols` and `SQLDescribeCol` on the five catalog columns.
- `sql_tables_then_fetch` — call (cursor left untouched), then `SQLFetch` and
  `SQLGetData` for column 1.
- `sql_tables_null_handle` — `SQLTables(NULL, ...)`: DM-screened.
- `sql_tables_empty_schema_null_table` — `(flex_odbc_test, "", null, null)`:
  the null-table boundary; the empty schema keeps the reference literal, so
  SQL Server returns 0 rows.
- `sql_tables_empty_schema_empty_table` — `(flex_odbc_test, "", "", null)`: the
  Power BI schema-enumeration shape. SQL Server returns 0 rows (reference-only);
  flex-odbc's samples return the one `dbo` schema row.
- `sql_tables_schema_wildcard` — `(flex_odbc_test, "%", null, null)`: an
  ordinary schema search pattern returning the two `dbo` tables.
- `sql_tables_all_catalogs` — `("%", "", "", "")`: the `SQL_ALL_CATALOGS`
  catalog list, which keeps precedence over the schema enumeration.

Each catalog call opens a cursor, so the four new scenarios end with a
`SQLCloseCursor` (`role: "setup"`, skipped by the matcher) before the statement
is reused.

There is deliberately **no before-connect scenario**: a statement handle cannot
exist on an allocated-but-unconnected connection (`SQLAllocHandle(STMT)` is
`08003`, captured by `alloc_stmt_on_allocated_connection`). There is also no
after-disconnect scenario: `SQLDisconnect` invalidates the connection's
statements (D1) uniformly, already pinned by
`get_type_info_after_disconnect` and the other statement scenarios; the host
applies the same rule to `SQLTables`.

## Expected outcomes

Captured from the SQL Server ODBC driver through the Windows Driver Manager.
`Match` is the fixture's matcher policy; `result` is never matched.

| Scenario | Call | Return | SQLSTATE | Match | Classification |
|---|---|---|---|---|---|
| `sql_tables_all` | `SQLTables` | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_tables_exact` | `SQLTables` | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_tables_wildcard` | `SQLTables` | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_tables_no_match` | `SQLTables` | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_tables_table_type` | `SQLTables` (TABLE, empty, VIEW) | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLCloseCursor` (setup) | `SQL_SUCCESS` | — | (setup, skipped) | |
| `sql_tables_null_vs_empty` | `SQLTables` (empty table/catalog/schema) | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLCloseCursor` (setup) | `SQL_SUCCESS` | — | (setup, skipped) | |
| `sql_tables_open_cursor` | `SQLExecDirect` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLTables` | `SQL_ERROR` | `24000` | return, sql_state | flex / portable |
| `sql_tables_after_prepare` | `SQLPrepare` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLTables` | `SQL_SUCCESS` | — | return | |
| | `SQLCloseCursor` | `SQL_SUCCESS` | — | return | |
| | `SQLExecute` | `SQL_ERROR` | `HY010` | return, sql_state | |
| `sql_tables_then_metadata` | `SQLTables` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLNumResultCols` | `SQL_SUCCESS` | — | return | |
| | `SQLDescribeCol` 1–5 | `SQL_SUCCESS` | — | return | |
| `sql_tables_then_fetch` | `SQLTables` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLFetch` | `SQL_SUCCESS` | — | return | |
| | `SQLGetData` col 1 | `SQL_SUCCESS` | — | return | |
| `sql_tables_null_handle` | `SQLTables(NULL, ...)` | `SQL_INVALID_HANDLE` | — | return | flex / dm |
| `sql_tables_empty_schema_null_table` | `SQLTables` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLCloseCursor` (setup) | `SQL_SUCCESS` | — | (setup, skipped) | |
| `sql_tables_empty_schema_empty_table` | `SQLTables` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLCloseCursor` (setup) | `SQL_SUCCESS` | — | (setup, skipped) | |
| `sql_tables_schema_wildcard` | `SQLTables` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLCloseCursor` (setup) | `SQL_SUCCESS` | — | (setup, skipped) | |
| `sql_tables_all_catalogs` | `SQLTables` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLCloseCursor` (setup) | `SQL_SUCCESS` | — | (setup, skipped) | |

Captured values recorded for reference only (never matched):

| Scenario | Captured result |
|---|---|
| `sql_tables_all` | 5 columns; 610 rows; kept rows: `customers`/`orders` as `TABLE`, catalog `flex_odbc_test`, schema `dbo`, `REMARKS` NULL |
| `sql_tables_exact` | 5 columns; 1 row (`customers`) |
| `sql_tables_wildcard` | 5 columns; 28 rows (system catalog views whose names start with `c`); kept row `customers` |
| `sql_tables_no_match` | 5 columns; 0 rows |
| `sql_tables_table_type` | `TABLE`: 4 rows (kept: `customers`, `orders`); `""`: 0 rows; `VIEW`: 606 rows (kept: none) |
| `sql_tables_null_vs_empty` | empty `TableName`: 0 rows; empty `CatalogName`: 0 rows; empty `SchemaName`: 0 rows |
| `sql_tables_open_cursor` | `[Microsoft][ODBC SQL Server Driver]Invalid cursor state` (origin: driver) |
| `sql_tables_after_prepare` | `[Microsoft][ODBC Driver Manager] Function sequence error` (origin recorded as driver; not matched) |
| `sql_tables_then_metadata` | `SQLNumResultCols` 5; columns `TABLE_CAT`/`TABLE_SCHEM`/`TABLE_NAME` `SQL_WVARCHAR(128)`, `TABLE_TYPE` `SQL_VARCHAR(32)`, `REMARKS` `SQL_VARCHAR(254)`; all nullable |
| `sql_tables_then_fetch` | first row column 1 is `flex_odbc_test` (indicator 14) |
| `sql_tables_empty_schema_null_table` | 5 columns; 0 rows |
| `sql_tables_empty_schema_empty_table` | 5 columns; 0 rows |
| `sql_tables_schema_wildcard` | 5 columns; 610 rows (kept rows: `customers`, `orders`) |
| `sql_tables_all_catalogs` | 5 columns; 5 rows (one per SQL Server catalog); kept rows: none |

## Reference-derived rules

- **Syntax.** `SQLRETURN SQLTables(SQLHSTMT StatementHandle,
  SQLCHAR *CatalogName, SQLSMALLINT NameLength1, SQLCHAR *SchemaName,
  SQLSMALLINT NameLength2, SQLCHAR *TableName, SQLSMALLINT NameLength3,
  SQLCHAR *TableType, SQLSMALLINT NameLength4)`.
- **Return codes.** `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
  `SQL_INVALID_HANDLE`.
- **Result set.** A standard result set on the statement, five reference
  columns, ordered by `TABLE_TYPE`, `TABLE_CAT`, `TABLE_SCHEM`, `TABLE_NAME`.
  It opens a cursor that is read with `SQLFetch`/`SQLGetData`/`SQLBindCol`, and
  `SQLNumResultCols`/`SQLDescribeCol`/`SQLColAttribute` describe it.
- **Filters.** See "Filter semantics" above. The host forwards the arguments
  verbatim and the backend applies the pattern/value-list matching.
- **Cursor state.** If a cursor is already open on the statement, the call is
  `SQL_ERROR`/`24000`; the capture shows the SQL Server driver returns it (not
  the DM) and the open cursor is not replaced or closed.
- **Prepared state.** A catalog call replaces the statement's query state. The
  capture shows `SQLExecute` after `SQLTables` is `SQL_ERROR`/`HY010`; the host
  clears the prepared state when it installs the catalog result. This matches
  `get_type_info_after_prepare`.
- **Invalid handles.** A null/bogus statement handle is
  `SQL_INVALID_HANDLE` (DM-screened). `SQLDisconnect` invalidates the
  connection's statements (D1), so a call afterwards is also
  `SQL_INVALID_HANDLE` (uniform statement rule, not separately captured here).
- **Diagnostics.** The reference lists `24000`, `08S01`, `HY000`, `HY001`,
  `HY008`, `HY009`, `HY010`, `HY013`, `HY090`, `HY117`, `HYC00`, `HYT00`,
  `HYT01`, `40001`, `40003`, `IM001`, `IM017`, and `IM018`. This slice
  exercises the cursor (`24000`), sequence (`HY010`), and handle paths.
  `HY090` (a negative length other than `SQL_NTS`) and `HYC00` (unsupported
  catalogs/schemas/patterns) are not captured; the DM screens the negative
  length before the driver. `HY009` is reachable under effective
  `SQL_ATTR_METADATA_ID = SQL_TRUE` (null identifier argument, phase-5 catalog
  scenarios), but the baseline never sets the attribute and defaults to
  `SQL_FALSE`, so no captured scenario exercises it.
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

From [SQLTables function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqltables-function?view=sql-server-ver17):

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

- `tables_success_without_result_is_hy000` — `SUCCESS` reply with no `Result`: `SQLTables` is `SQL_ERROR`, `SQLGetDiagRec` reports `HY000`, and no zero-column cursor opens.
- `tables_success_with_info_without_result_is_hy000` — the same with status `SUCCESS_WITH_INFO`: still `SQL_ERROR`/`HY000`, not `SQL_SUCCESS_WITH_INFO`.
- `tables_malformed_reply_leaves_statement_idle` — after the malformed success, `SQLFetch` and `SQLNumResultCols` are each `SQL_ERROR`/`HY010`.
- `tables_malformed_reply_from_prepared_state` — prepare a SELECT, then receive the malformed success: `SQLExecute`, `SQLFetch`, and `SQLNumResultCols` are each `SQL_ERROR`/`HY010` (the prior state is not restored).
- `tables_result_without_page_is_empty_cursor` — `SUCCESS` with the five-column `Result` and no `Page`: `SQL_SUCCESS`, `SQLNumResultCols` 5, `SQLFetch` `SQL_NO_DATA`.
- `tables_well_formed_reply_unchanged` — the existing `statement_tables` success path stays green.

| Case | Reply | Expected return | SQLSTATE | After |
|---|---|---|---|---|
| `tables_success_without_result_is_hy000` | `SUCCESS`, no `Result` | `SQL_ERROR` | `HY000` | no cursor; diagnostic posted |
| `tables_success_with_info_without_result_is_hy000` | `SUCCESS_WITH_INFO`, no `Result` | `SQL_ERROR` | `HY000` | no cursor; diagnostic posted |
| `tables_malformed_reply_leaves_statement_idle` | `SUCCESS`, no `Result`, then `SQLFetch`/`SQLNumResultCols` | `SQL_ERROR` | `HY010` | statement idle |
| `tables_malformed_reply_from_prepared_state` | prepared, then `SUCCESS`, no `Result`, then `SQLExecute`/`SQLFetch`/`SQLNumResultCols` | `SQL_ERROR` | `HY010` | prepared state not restored |
| `tables_result_without_page_is_empty_cursor` | `SUCCESS`, `Result`, no `Page` | `SQL_SUCCESS` | — | cursor open, 5 columns, 0 rows; `SQLFetch` `SQL_NO_DATA` |
| `tables_well_formed_reply_unchanged` | `SUCCESS`, `Result` + `Page` | `SQL_SUCCESS` | — | unchanged |

Replay / portability: host-only `flex` / `portable` behavior exercised by the
SDK conformance tier; no baseline scenario, no `PENDING_REPLAY` entry, and no
golden-list change.

## Replay plan

- **`DriverApi` surface.** Add a `tables(statement, catalog, schema, table,
  table_type)` method named after the entrypoint (`SQLTables` → `tables`), each
  filter represented so a null pointer, a NUL-terminated buffer, and an
  explicit length can be passed. The runner decodes the step args
  `catalog`/`schema`/`table`/`tableType` (`"null"`/`"nts"`/`"explicit"`), the
  corresponding `*Text`, and `*Length`.
- **Call decoding.** The handle is `"stmt"`/`"null"`; a null handle goes to the
  driver and returns `SQL_INVALID_HANDLE`. No result summary is needed: the
  fixture matches only `return`/`sql_state`, and the recorded `result` is
  reference-only. Later metadata/fetch steps read the cursor through the
  existing methods.
- **Registry.** `"SQLTables"` is in `KNOWN_CALLS` and `SUPPORTED_CALLS` in
  `test-harness/src/function_baseline_replay.rs` with its `execute_step` arm.
  The four new scenarios use that same mapping, so no registry change is
  needed.
- **`PENDING_REPLAY`.** No explicit entries are added or removed. All fourteen
  flex/portable scenarios replay green through the existing mapping;
  `sql_tables_null_handle` is flex/dm and never replays.
- **Golden list.** The four new names are added to
  `replayable_scenarios_are_the_expected_set` in
  `test-harness/src/function_baseline_replay.rs` in the fixture commit; the
  existing ten are already listed. The golden replay test and the
  fixture-validation unit tests pass.
- **Assertions.** `step_matches`; `match` is `["return"]` for every successful
  call and `["return", "sql_state"]` for the `24000` and `HY010` errors. No
  `result` field is matched. The `SQLCloseCursor` steps between catalog calls
  (`sql_tables_table_type`, `sql_tables_null_vs_empty`) and after each of the
  four new single-call scenarios are `role: "setup"` (state reproduction), so
  the matcher skips them.
- **Value policy.** The fixtures never pin a row value or column size. The mock
  and CSV samples return `customers`/`orders` as `TABLE`, and the mock and Java
  samples return `(flex_odbc_test, dbo, NULL, NULL, NULL)` for the
  schema-enumeration shape; their test layers pin their own rows and column
  metadata.

Per-scenario replay outcome:

| Scenario | Outcome |
|---|---|
| `sql_tables_all` | green (`SQL_SUCCESS`) |
| `sql_tables_exact` | green |
| `sql_tables_wildcard` | green |
| `sql_tables_no_match` | green (successful empty result) |
| `sql_tables_table_type` | green (three calls + setup closes) |
| `sql_tables_null_vs_empty` | green |
| `sql_tables_open_cursor` | green (`SQL_ERROR`/`24000`) |
| `sql_tables_after_prepare` | green (`SQLExecute` `HY010`) |
| `sql_tables_then_metadata` | green (metadata reads the catalog IRD) |
| `sql_tables_then_fetch` | green (fetch/get-data read the catalog page) |
| `sql_tables_null_handle` | never replays (dm); host-only test pins `SQL_INVALID_HANDLE` |
| `sql_tables_empty_schema_null_table` | green (return only; the 0-row result is reference-only) |
| `sql_tables_empty_schema_empty_table` | green (return only; the mock's schema row is not matched) |
| `sql_tables_schema_wildcard` | green (return only; rows not matched) |
| `sql_tables_all_catalogs` | green (SQL_ALL_CATALOGS already implemented) |

## Test pin (red)

Test-first: the Java sample test below is red until the coder implements
`TableCatalog.rows`. The Rust harness cases are the coder's; the fixture commit
itself stays Rust-green (data plus golden list only).

### Java sample (red)

`samples/java-sample/src/test/java/dev/flexconnect/odbc/model/CatalogIdentityTest.java`
is extended; its existing cases stay green.

- `emptySchemaWithEmptyTableEnumeratesTheSchema` — `(flex_odbc_test, "", "",
  null)` returns exactly one row `(flex_odbc_test, dbo, NULL, NULL, NULL)`.
- `emptySchemaWithNullTableMatchesNoTable` — `(flex_odbc_test, "", null, null)`
  returns 0 rows.
- `schemaWildcardReturnsBothTables` — `(flex_odbc_test, "%", null, null)`
  returns the two tables.
- `allCatalogsTakesPrecedenceOverSchemaEnumeration` — `("%", "", "", null)`
  still returns the catalog row.

Red capture (2026-12-15): `mvn -q -f samples\java-sample\pom.xml test
-Dtest=CatalogIdentityTest` runs 26 tests with 1 failure —
`emptySchemaWithEmptyTableEnumeratesTheSchema` expected 1 but was 0; the other
25 pass. It clears when the coder adds the schema enumeration to
`TableCatalog.rows`.

### Harness conformance (coder-owned Rust)

`test-harness/tests/statement_tables.rs`:

- `tables_empty_schema_enumerates_schemas` — `(flex_odbc_test, "", "", null)`
  returns one `(flex_odbc_test, dbo, NULL, NULL, NULL)` row.
- `tables_empty_schema_null_table_is_empty` — `(flex_odbc_test, "", null,
  null)` is `SQL_SUCCESS` with 0 rows.
- `tables_all_catalogs_unchanged` — `("%", "", "", "")` still returns the
  catalog row `(flex_odbc_test, NULL, NULL, NULL, NULL)`, and `("%", null,
  null, null)` still returns the two table rows.

## Conflicts / pending

- **Empty `SchemaName` with an empty `TableName` is a driver decision.** The
  reference says an empty `SchemaName` denotes "those tables that do not have
  schemas" and "a zero-length search pattern ... matches only the empty string
  (\"\")", and it defines no schema-level enumeration keyed on an empty schema;
  only `SQL_ALL_SCHEMAS` enumerates. SQL Server therefore returns 0 rows for
  `(flex_odbc_test, "", "", null)` (captured reference-only by
  `sql_tables_empty_schema_empty_table`). The flex-odbc samples deliberately
  diverge for that one shape — schema `""` together with table `""` under a
  concrete catalog enumerates one row per schema, as the Power BI connector
  requires (flex-powerbi-connector required-changes §4.1). The empty schema with
  a **null** table keeps the reference literal (0 rows), and `("%", "", "")`
  keeps `SQL_ALL_CATALOGS` precedence. See "Schema enumeration (Power BI)".
- **Empty `TableType` is undefined by the reference.** The SQLTables reference
  defines a non-empty `TableType` as a value list and a null pointer as
  `SQL_ALL_TABLE_TYPES`, but says nothing about a valid zero-length string.
  The capture records SQL Server returning `SQL_SUCCESS` with **zero rows**.
  The host forwards the filter verbatim (field present, empty text) and the
  backend decides; the result is never matched, so replay pins only
  `SQL_SUCCESS`. Recorded here so the backend behavior is a deliberate choice,
  not an accident.
- **`HY024` is not a `SQLTables` SQLSTATE.** The reference's diagnostics table
  lists `HY009`/`HY090`/`HYC00` among the input states, not `HY024`; the spec
  covers the actual table. `HY009` belongs to effective
  `SQL_ATTR_METADATA_ID = SQL_TRUE` (phase-5 catalog scenarios); the captured
  baseline leaves the attribute at its `SQL_FALSE` default. `HY090` is
  DM-screened.
- **SQL Server returns wide character columns.** `TABLE_CAT`, `TABLE_SCHEM`,
  and `TABLE_NAME` are `SQL_WVARCHAR(128)` where the reference says `Varchar`.
  This is the same character family and the reference permits
  driver-defined metadata; it is not a capture/reference conflict.
- **Captured rows are not portable.** SQL Server returns its own catalog
  (`flex_odbc_test`), schema (`dbo`), system catalog views, and 610 unfiltered
  rows; the new scenarios add a 0-row empty-schema result and five catalog rows.
  The helper keeps only the sample catalog's `customers`/`orders` rows and
  records the total row count; none of it is matched.
- **No before-connect or after-disconnect scenarios.** A statement cannot be
  allocated before connect, and disconnect invalidates statements uniformly
  (D1); see "Scenarios". Not a reference gap.
- **`SQL_ATTR_METADATA_ID` is implemented in phase 5.** The default
  pattern/value-list mode is what the capture exercises (`SQL_FALSE`); the
  identifier mode and its `HY009` path are reference-derived, no-capture
  scenarios in `docs/test-specs/phase-5/sql-attributes.md` and the per-catalog
  phase-5 specs. The `SQL_ALL_CATALOGS`/`SQL_ALL_SCHEMAS` interaction under
  `SQL_TRUE` is the recorded open ambiguity.
