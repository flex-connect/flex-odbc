# SQLForeignKeys (Phase 5)

## Reference

- [SQLForeignKeys function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlforeignkeys-function?view=sql-server-ver17)
  — syntax, the twelve arguments (six names and six lengths), the three
  modes, the `HY009` both-null-table rule, the 14-column result set, and the
  per-mode ordering rule.
- [Arguments in Catalog Functions](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/arguments-in-catalog-functions?view=sql-server-ver17)
  — `SQL_ATTR_METADATA_ID` `SQL_FALSE` (the default) makes these ordinary
  argument values; `SQL_TRUE` makes all six identifier arguments.
- `um/sql.h` and `um/sqlext.h` (Windows SDK 10.0.26100.0) — `SQL_NTS` (-3) and
  the ANSI entrypoint signature.

ANSI `SQLForeignKeys` only. `SQLForeignKeysW` is a **separate later Phase 5
PR** (it is on the remaining W-list) and is out of scope for this slice; this
fixture adds no wide export.

## Reference digest

Verbatim from the page above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLForeignKeys(
     SQLHSTMT       StatementHandle,
     SQLCHAR *      PKCatalogName,
     SQLSMALLINT    NameLength1,
     SQLCHAR *      PKSchemaName,
     SQLSMALLINT    NameLength2,
     SQLCHAR *      PKTableName,
     SQLSMALLINT    NameLength3,
     SQLCHAR *      FKCatalogName,
     SQLSMALLINT    NameLength4,
     SQLCHAR *      FKSchemaName,
     SQLSMALLINT    NameLength5,
     SQLCHAR *      FKTableName,
     SQLSMALLINT    NameLength6);
```

### Arguments

*StatementHandle* [Input] Statement handle.

*PKCatalogName* [Input] Primary key table catalog name. If a driver supports
catalogs for some tables but not for others, such as when the driver retrieves
data from different DBMSs, an empty string ("") denotes those tables that do
not have catalogs. *PKCatalogName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*PKCatalogName* is treated as an identifier and its case is not significant.
If it is SQL_FALSE, *PKCatalogName* is an ordinary argument; it is treated
literally, and its case is significant. For more information, see [Arguments
in Catalog Functions](../develop-app/arguments-in-catalog-functions).

*NameLength1* [Input] Length of \**PKCatalogName*, in characters.

*PKSchemaName* [Input] Primary key table schema name. If a driver supports
schemas for some tables but not for others, such as when the driver retrieves
data from different DBMSs, an empty string ("") denotes those tables that do
not have schemas. *PKSchemaName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*PKSchemaName* is treated as an identifier and its case is not significant.
If it is SQL_FALSE, *PKSchemaName* is an ordinary argument; it is treated
literally, and its case is significant.

*NameLength2* [Input] Length of \**PKSchemaName*, in characters.

*PKTableName* [Input] Primary key table name. *PKTableName* cannot contain a
string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*PKTableName* is treated as an identifier and its case is not significant. If
it is SQL_FALSE, *PKTableName* is an ordinary argument; it is treated
literally, and its case is significant.

*NameLength3* [Input] Length of \**PKTableName*, in characters.

*FKCatalogName* [Input] Foreign key table catalog name. If a driver supports
catalogs for some tables but not for others, such as when the driver retrieves
data from different DBMSs, an empty string ("") denotes those tables that do
not have catalogs. *FKCatalogName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*FKCatalogName* is treated as an identifier and its case is not significant.
If it is SQL_FALSE, *FKCatalogName* is an ordinary argument; it is treated
literally, and its case is significant. For more information, see [Arguments
in Catalog Functions](../develop-app/arguments-in-catalog-functions).

*NameLength4* [Input] Length of \**FKCatalogName*, in characters.

*FKSchemaName* [Input] Foreign key table schema name. If a driver supports
schemas for some tables but not for others, such as when the driver retrieves
data from different DBMSs, an empty string ("") denotes those tables that do
not have schemas. *FKSchemaName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*FKSchemaName* is treated as an identifier and its case is not significant.
If it is SQL_FALSE, *FKSchemaName* is an ordinary argument; it is treated
literally, and its case is significant.

*NameLength5* [Input] Length of \**FKSchemaName*, in characters.

*FKTableName* [Input] Foreign key table name. *FKTableName* cannot contain a
string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*FKTableName* is treated as an identifier and its case is not significant. If
it is SQL_FALSE, *FKTableName* is an ordinary argument; it is treated
literally, and its case is significant.

*NameLength6* [Input] Length of \**FKTableName*, in characters.

### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or
SQL_INVALID_HANDLE.

### SQLSTATE (Diagnostics)

When **SQLForeignKeys** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values typically returned by
**SQLForeignKeys** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL_NO_DATA, and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL_NO_DATA. A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back because of a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*, and then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | (DM) The arguments *PKTableName* and *FKTableName* were both null pointers. The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, the *FKCatalogName* or *PKCatalogName* argument was a null pointer, and the SQL_CATALOG_NAME *InfoType* returns that catalog names are supported. (DM) The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, and the *FKSchemaName*, *PKSchemaName*, *FKTableName*, or *PKTableName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the SQLForeignKeys function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the name length arguments was less than 0 but not equal to SQL_NTS. The value of one of the name length arguments exceeded the maximum length value for the corresponding name. (See "Comments.") |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A catalog name was specified, and the driver or data source does not support catalogs. A schema name was specified, and the driver or data source does not support schemas. The combination of the current settings of the SQL_ATTR_CONCURRENCY and SQL_ATTR_CURSOR_TYPE statement attributes was not supported by the driver or data source. The SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_VARIABLE, and the SQL_ATTR_CURSOR_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL_ATTR_QUERY_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Comments (modes, ordering, result set)

If \**PKTableName* contains a table name, **SQLForeignKeys** returns a result
set that contains the primary key of the specified table and all the foreign
keys that refer to it. The list of foreign keys in other tables does not
include foreign keys that point to unique constraints in the specified table.

If \**FKTableName* contains a table name, **SQLForeignKeys** returns a result
set that contains all the foreign keys in the specified table that point to
primary keys in other tables, and the primary keys in the other tables to
which they refer. The list of foreign keys in the specified table does not
contain foreign keys that refer to unique constraints in other tables.

If both \**PKTableName* and \**FKTableName* contain table names,
**SQLForeignKeys** returns the foreign keys in the table specified in
\**FKTableName* that refer to the primary key of the table specified in
\**PKTableName*. This should be one key at most.

**SQLForeignKeys** returns results as a standard result set. If the foreign
keys associated with a primary key are requested, the result set is ordered by
FKTABLE_CAT, FKTABLE_SCHEM, FKTABLE_NAME, and KEY_SEQ. If the primary keys
associated with a foreign key are requested, the result set is ordered by
PKTABLE_CAT, PKTABLE_SCHEM, PKTABLE_NAME, and KEY_SEQ. The following table
lists the columns in the result set.

The following table lists the columns in the result set. Additional columns
beyond column 14 (REMARKS) can be defined by the driver. An application should
gain access to driver-specific columns by counting down from the end of the
result set instead of specifying an explicit ordinal position.

| Column name | Column number | Data type | Comments |
| --- | --- | --- | --- |
| PKTABLE_CAT (ODBC 1.0) | 1 | Varchar | Primary key table catalog name; NULL if not applicable to the data source. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have catalogs. |
| PKTABLE_SCHEM (ODBC 1.0) | 2 | Varchar | Primary key table schema name; NULL if not applicable to the data source. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have schemas. |
| PKTABLE_NAME (ODBC 1.0) | 3 | Varchar not NULL | Primary key table name. |
| PKCOLUMN_NAME (ODBC 1.0) | 4 | Varchar not NULL | Primary key column name. The driver returns an empty string for a column that does not have a name. |
| FKTABLE_CAT (ODBC 1.0) | 5 | Varchar | Foreign key table catalog name; NULL if not applicable to the data source. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have catalogs. |
| FKTABLE_SCHEM (ODBC 1.0) | 6 | Varchar | Foreign key table schema name; NULL if not applicable to the data source. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have schemas. |
| FKTABLE_NAME (ODBC 1.0) | 7 | Varchar not NULL | Foreign key table name. |
| FKCOLUMN_NAME (ODBC 1.0) | 8 | Varchar not NULL | Foreign key column name. The driver returns an empty string for a column that does not have a name. |
| KEY_SEQ (ODBC 1.0) | 9 | Smallint not NULL | Column sequence number in key (starting with 1). |
| UPDATE_RULE (ODBC 1.0) | 10 | Smallint | Action to be applied to the foreign key when the SQL operation is **UPDATE**. Can have one of the following values. (The referenced table is the table that has the primary key; the referencing table is the table that has the foreign key.) SQL_CASCADE: When the primary key of the referenced table is updated, the foreign key of the referencing table is also updated. SQL_NO_ACTION: If an update of the primary key of the referenced table would cause a "dangling reference" in the referencing table (that is, rows in the referencing table would have no counterparts in the referenced table), the update is rejected. If an update of the foreign key of the referencing table would introduce a value that does not exist as a value of the primary key of the referenced table, the update is rejected. (This action is the same as the SQL_RESTRICT action in ODBC 2*.x*.) SQL_SET_NULL: When one or more rows in the referenced table are updated in such a way that one or more components of the primary key are changed, the components of the foreign key in the referencing table that correspond to the changed components of the primary key are set to NULL in all matching rows of the referencing table. SQL_SET_DEFAULT: When one or more rows in the referenced table are updated in such a way that one or more components of the primary key are changed, the components of the foreign key in the referencing table that correspond to the changed components of the primary key are set to the applicable default values in all matching rows of the referencing table. NULL if not applicable to the data source. |
| DELETE_RULE (ODBC 1.0) | 11 | Smallint | Action to be applied to the foreign key when the SQL operation is **DELETE**. Can have one of the following values. (The referenced table is the table that has the primary key; the referencing table is the table that has the foreign key.) SQL_CASCADE: When a row in the referenced table is deleted, all the matching rows in the referencing tables are also deleted. SQL_NO_ACTION: If a delete of a row in the referenced table would cause a "dangling reference" in the referencing table (that is, rows in the referencing table would have no counterparts in the referenced table), the update is rejected. (This action is the same as the SQL_RESTRICT action in ODBC 2*.x*.) SQL_SET_NULL: When one or more rows in the referenced table are deleted, each component of the foreign key of the referencing table is set to NULL in all matching rows of the referencing table. SQL_SET_DEFAULT: When one or more rows in the referenced table are deleted, each component of the foreign key of the referencing table is set to the applicable default in all matching rows of the referencing table. NULL if not applicable to the data source. |
| FK_NAME (ODBC 2.0) | 12 | Varchar | Foreign key name. NULL if not applicable to the data source. |
| PK_NAME (ODBC 2.0) | 13 | Varchar | Primary key name. NULL if not applicable to the data source. |
| DEFERRABILITY (ODBC 3.0) | 14 | Smallint | SQL_INITIALLY_DEFERRED, SQL_INITIALLY_IMMEDIATE, SQL_NOT_DEFERRABLE. |

## Scope of this slice

`SQLForeignKeys` is **sidecar-backed**, like `SQLTables`/`SQLColumns`/
`SQLPrimaryKeys`: the backend owns the foreign-key catalog, the host forwards
the six names verbatim, and the backend returns the rows. The SQL Server
capture is the oracle only for the call's **shape**: return codes, `SQLSTATE`s,
the three modes, filter behavior, sequence rules, and the result-set columns.
The captured row values (the SQL Server schema, its catalog `flex_odbc_test`,
`PK_customers`/`FK_orders_customers`, the rule codes, and so on) are
**backend-specific and reference-only**; no scenario matches `result` and the
fixture never pins a row value.

### The three modes

`PKTableName` and `FKTableName` each select a mode; at most one per call may
be null, and **both may not be null at once** (`SQL_ERROR`/`HY009`, DM):

- **PK specified, FK null** — the primary key of `PKTableName` and every foreign
  key in other tables that refers to it; ordered by `FKTABLE_CAT`,
  `FKTABLE_SCHEM`, `FKTABLE_NAME`, `KEY_SEQ`.
- **FK specified, PK null** — every foreign key in `FKTableName` that points to
  a primary key in another table, and those primary keys; ordered by
  `PKTABLE_CAT`, `PKTABLE_SCHEM`, `PKTABLE_NAME`, `KEY_SEQ`.
- **Both specified** — the foreign keys in `FKTableName` that refer to the
  primary key of `PKTableName` ("one key at most").

Under the effective `SQL_FALSE` default (the baseline never sets
`SQL_ATTR_METADATA_ID`, which is implemented at both scopes in phase 5), a null
catalog/schema leaves that side unconstrained and a null table name is the mode
selector or the both-null `HY009`. A valid zero-length string denotes tables
with no catalog/schema; a zero-length table name is a literal empty name. All
six names are literal values, not search patterns (`%`/`_` match themselves).
Under effective `SQL_TRUE` all six are identifiers: any null pointer is `HY009`
(including a single null table name, which no longer selects a mode),
nondelimited text is folded uppercase with trailing spaces removed and
case-insensitive matching, a `"`-delimited string is literal between the
delimiters, and `%`/`_` are literal (phase-5 scenarios
`foreign_keys_metadata_id_true_*`, no capture).

### Result-set columns (reference)

Exactly the reference's 14 columns, in this order: `PKTABLE_CAT`,
`PKTABLE_SCHEM`, `PKTABLE_NAME`, `PKCOLUMN_NAME`, `FKTABLE_CAT`,
`FKTABLE_SCHEM`, `FKTABLE_NAME`, `FKCOLUMN_NAME`, `KEY_SEQ`, `UPDATE_RULE`,
`DELETE_RULE`, `FK_NAME`, `PK_NAME`, `DEFERRABILITY`. The SQL Server capture
returns the ten character columns as `SQL_WVARCHAR` and `KEY_SEQ`,
`UPDATE_RULE`, `DELETE_RULE`, and `DEFERRABILITY` as `SQL_SMALLINT`; the
host installs the backend's `Result` unchanged (same character family as the
`SQLPrimaryKeys` capture; see "Conflicts / pending"). A driver may define
additional columns beyond column 14.

### Host behavior to pin

- A negative name length other than `SQL_NTS` with a non-null name is
  `HY090` (reference DM).
- `HY009` applies **only** when `PKTableName` and `FKTableName` are both null
  pointers; a single null table leaves that side unconstrained.
- An open cursor is `SQL_ERROR`/`24000` checked before any state change; the
  open cursor is not replaced or closed.
- A successful call installs the reply's `Result`/`Page` and opens a cursor,
  clears prepared state (a following `SQLExecute` is `HY010`), and later
  metadata/fetch read the catalog IRD/page.
- A stale or disconnected handle is `SQL_INVALID_HANDLE` (D1); a null handle is
  DM-screened and never reaches the driver.

### Implementation approach (the coder's contract)

- **Wire request.** Add `GetForeignKeysRequest` with `connection_id`,
  `statement_id`, proto3-optional `pk_catalog`/`pk_schema`/`pk_table` and
  `fk_catalog`/`fk_schema`/`fk_table`, plus `max_rows = PAGE_SIZE` (500). Field
  presence is the null-pointer distinction for each of the six names; a
  zero-length string stays present and distinct. The envelope request entry is
  `get_foreign_keys = 28` (27 is `get_primary_keys`, 30 is `cancel`).
- **Reply and follow-up pages.** The backend answers with the existing
  `OperationResponse` `Result`/`Page` shape (14 columns, rows ordered by the
  reference's per-mode rule). Later pages reuse the existing `fetch` request,
  keyed by `(connection_id, statement_id)`.
- **Host.** Validate the statement handle and connection state, run the
  `24000` open-cursor gate, reject both-null table names with `HY009` and a
  negative name length (other than `SQL_NTS`) with `HY090`, forward the six
  filters verbatim (no host-side matching), install the returned `Result`/`Page`
  on the statement and open a cursor, and **clear any prepared state**. A
  stale/disconnected statement is `SQL_INVALID_HANDLE`.
- **Errors.** A transport failure is `08S01` with the sidecar shut down; an
  unexpected or malformed reply is `HY000`; a backend rejection is mapped from
  the operation reply.
- **Sample rows.** The sample catalog and the baseline schema both have
  `orders.customer_id` -> `customers.customer_id` (PK `PK_customers`, FK
  `FK_orders_customers`). Those values are backend-specific and reference-only;
  the mock sidecar and the CSV samples pin them in their own test layers, and
  this fixture never matches them.

### Capture helper

`tools/sqlserver-baseline/Scenarios/ForeignKeysScenarios.cs`
(`Scenarios.ForeignKeys`) is appended to `Catalog.All` after
`Scenarios.PrimaryKeys`, keeping the checked-in JSON insertion-only.
`ScenarioContext.GetForeignKeys` records each filter's kind in the step args:

- `pkCatalog`/`pkSchema`/`pkTable`/`fkCatalog`/`fkSchema`/`fkTable`: `"null"`,
  `"nts"`, or `"explicit"`.
- `<name>Text`: the ANSI text for the non-null kinds (an empty string is
  recorded as `""`, distinct from a null pointer).
- `<name>Length`: the character count for the `"explicit"` kind only.

On success the helper reads the result set with
`SQLNumResultCols`/`SQLDescribeCol`/`SQLFetch`/`SQLGetData` in the `Run`
customize hook, outside the recorded steps. It stores `columnCount`, the
returned column definitions, the total `rowCount`, and rows whose
`PKTABLE_NAME` or `FKTABLE_NAME` is one of the sample catalog's tables, with the
14 reference fields. Those values are reference-only and never matched.
Scenarios that exercise the cursor pass `readResult: false`.

## Scenarios

All scenarios live in `tools/sqlserver-baseline/Scenarios/ForeignKeysScenarios.cs`
(`Scenarios.ForeignKeys`).

- `sql_foreign_keys_both_null` — all six filters null: the reference's
  both-null-table rule (`HY009`).
- `sql_foreign_keys_pk_table` — `PKTableName` `"customers"` (`SQL_NTS`), FK side
  null: the PK-specified mode.
- `sql_foreign_keys_fk_table` — `FKTableName` `"orders"`, PK side null: the
  FK-specified mode.
- `sql_foreign_keys_both_tables` — `PKTableName` `"customers"` and
  `FKTableName` `"orders"`: the one key between them.
- `sql_foreign_keys_pk_table_wildcard` — `PKTableName` `"c%"`: literal, not a
  search pattern, so a successful empty result.
- `sql_foreign_keys_schema` — both schema names `"dbo"` with both table names:
  schema match on each side.
- `sql_foreign_keys_schema_no_match` — `FKSchemaName` `"no_such_schema_xyz"`: a
  successful, empty result set.
- `sql_foreign_keys_catalog` — both catalog names `"flex_odbc_test"` with both
  table names: catalog match on each side.
- `sql_foreign_keys_catalog_no_match` — `FKCatalogName`
  `"no_such_catalog_xyz"`: a successful, empty result set.
- `sql_foreign_keys_no_match` — `FKTableName` `"no_such_table_xyz"`: a
  successful, empty result set.
- `sql_foreign_keys_null_vs_empty` — both table names null (`HY009`), then
  `FKTableName` `""` with the PK side null (successful empty): the
  required-argument contrast.
- `sql_foreign_keys_negative_length` — `FKTableName` `"orders"` with an
  explicit `NameLength6` of `-5`: `HY090`.
- `sql_foreign_keys_open_cursor` — `SQLExecDirect` a SELECT (cursor open, no
  fetch), then call with a valid FK table: `24000`.
- `sql_foreign_keys_after_prepare` — prepare a SELECT, call, `SQLCloseCursor`,
  `SQLExecute`: shows the prepared state was cleared (`HY010`).
- `sql_foreign_keys_then_metadata` — call (cursor left untouched), then
  `SQLNumResultCols` and `SQLDescribeCol` on the 14 reference columns.
- `sql_foreign_keys_then_fetch` — call (cursor left untouched), then `SQLFetch`
  and `SQLGetData` for column 1.
- `sql_foreign_keys_null_handle` — `SQLForeignKeys(NULL, ...)`: DM-screened.

There is deliberately **no before-connect scenario**: a statement handle cannot
exist on an allocated-but-unconnected connection (`SQLAllocHandle(STMT)` is
`08003`). There is also no after-disconnect scenario: `SQLDisconnect`
invalidates the connection's statements uniformly (D1).

## Expected outcomes

Captured from the SQL Server ODBC driver through the Windows Driver Manager.
`Match` is the fixture's matcher policy; `result` is never matched.

| Scenario | Call | Return | SQLSTATE | Match | Classification |
|---|---|---|---|---|---|
| `sql_foreign_keys_both_null` | `SQLForeignKeys` (both tables null) | `SQL_ERROR` | `HY009` | return, sql_state | flex / dm |
| `sql_foreign_keys_pk_table` | `SQLForeignKeys` (`customers` PK) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_foreign_keys_fk_table` | `SQLForeignKeys` (`orders` FK) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_foreign_keys_both_tables` | `SQLForeignKeys` (`customers`, `orders`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_foreign_keys_pk_table_wildcard` | `SQLForeignKeys` (`c%` PK) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_foreign_keys_schema` | `SQLForeignKeys` (`dbo`/`dbo`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_foreign_keys_schema_no_match` | `SQLForeignKeys` (bad FK schema) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_foreign_keys_catalog` | `SQLForeignKeys` (`flex_odbc_test` both) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_foreign_keys_catalog_no_match` | `SQLForeignKeys` (bad FK catalog) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_foreign_keys_no_match` | `SQLForeignKeys` (bad FK table) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_foreign_keys_null_vs_empty` | `SQLForeignKeys` (both tables null) | `SQL_ERROR` | `HY009` | return, sql_state | flex / dm |
| | `SQLForeignKeys` (`""` FK table) | `SQL_SUCCESS` | — | return | |
| `sql_foreign_keys_negative_length` | `SQLForeignKeys` (`NameLength6` -5) | `SQL_ERROR` | `HY090` | return, sql_state | flex / dm |
| `sql_foreign_keys_open_cursor` | `SQLExecDirect` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLForeignKeys` | `SQL_ERROR` | `24000` | return, sql_state | |
| `sql_foreign_keys_after_prepare` | `SQLPrepare` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLForeignKeys` | `SQL_SUCCESS` | — | return | |
| | `SQLCloseCursor` | `SQL_SUCCESS` | — | return | |
| | `SQLExecute` | `SQL_ERROR` | `HY010` | return, sql_state | |
| `sql_foreign_keys_then_metadata` | `SQLForeignKeys` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLNumResultCols` | `SQL_SUCCESS` | — | return | |
| | `SQLDescribeCol` 1–14 | `SQL_SUCCESS` | — | return | |
| `sql_foreign_keys_then_fetch` | `SQLForeignKeys` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLFetch` | `SQL_SUCCESS` | — | return | |
| | `SQLGetData` col 1 | `SQL_SUCCESS` | — | return | |
| `sql_foreign_keys_null_handle` | `SQLForeignKeys(NULL, ...)` | `SQL_INVALID_HANDLE` | — | return | flex / dm |

Captured values recorded for reference only (never matched):

| Scenario | Captured result |
|---|---|
| `sql_foreign_keys_both_null` | `[Microsoft][ODBC Driver Manager] Invalid use of null pointer` |
| `sql_foreign_keys_pk_table` | 14 columns; 1 row (the sample pair) |
| `sql_foreign_keys_fk_table` | 14 columns; 1 row (the sample pair) |
| `sql_foreign_keys_both_tables` | 14 columns; 1 row: `flex_odbc_test`/`dbo`/`customers`/`customer_id` -> `flex_odbc_test`/`dbo`/`orders`/`customer_id`, `KEY_SEQ` 1, `UPDATE_RULE` 1, `DELETE_RULE` 1, `FK_orders_customers`, `PK_customers`, `DEFERRABILITY` 7 |
| `sql_foreign_keys_pk_table_wildcard` | 14 columns; 0 rows (literal `c%`) |
| `sql_foreign_keys_schema` | 14 columns; 1 row (the sample pair) |
| `sql_foreign_keys_schema_no_match` | 14 columns; 0 rows |
| `sql_foreign_keys_catalog` | 14 columns; 1 row (the sample pair) |
| `sql_foreign_keys_catalog_no_match` | 14 columns; 0 rows |
| `sql_foreign_keys_no_match` | 14 columns; 0 rows |
| `sql_foreign_keys_null_vs_empty` | null tables: `HY009`; `""`: 14 columns, 0 rows |
| `sql_foreign_keys_negative_length` | `[Microsoft][ODBC Driver Manager] Invalid string or buffer length` |
| `sql_foreign_keys_open_cursor` | `[Microsoft][ODBC SQL Server Driver]Invalid cursor state` |
| `sql_foreign_keys_after_prepare` | `SQLExecute` `HY010` (message not matched) |
| `sql_foreign_keys_then_metadata` | `SQLNumResultCols` 14; `SQLDescribeCol` 1–14 all `SQL_SUCCESS` |
| `sql_foreign_keys_then_fetch` | first row column 1 is `flex_odbc_test` |
| `sql_foreign_keys_null_handle` | `SQL_INVALID_HANDLE`, origin `dm` |

## Resolved decisions

- **Both-null tables.** The reference's `HY009` first clause is the only
  argument-level rule here. A single null table is legal and selects one of the
  first two modes; the capture confirms `HY009` only for both null.
  `GetForeignKeysRequest` models this with all six names as optional strings
  and the host enforcing the both-null rule.
- **Null vs empty.** A null `PKCatalogName`/`PKSchemaName`/`FKCatalogName`/
  `FKSchemaName`/table leaves that side unconstrained; `""` denotes tables with
  no catalog/schema, or a literal empty table name. `sql_foreign_keys_null_vs_empty`
  pins the both-null `HY009` then the empty table's successful empty result.
- **Negative length.** A negative name length other than `SQL_NTS` with a
  non-null name is `HY090` (reference DM; capture message from the Driver
  Manager). The scenario is classified `dm`.
- **Open-cursor order.** The `24000` gate is checked with a valid FK table, so
  it is not masked by the both-null check; the capture shows
  `SQL_ERROR`/`24000` and the open cursor is not replaced.
- **Prepared state.** A successful catalog call replaces the statement's query
  state; `SQLExecute` afterwards is `SQL_ERROR`/`HY010` (captured).
- **Invalid handles.** A null handle is `SQL_INVALID_HANDLE` (DM-screened).
  Stale handles and disconnected connections are `SQL_INVALID_HANDLE`
  uniformly (D1), not separately captured.
- **14 result columns and their source.** The backend supplies the 14 columns
  in the reply's `Result`; the host installs that shape and does not synthesize
  values. The SQL Server capture returns the ten character columns as
  `SQL_WVARCHAR` and the four rule/sequence columns as `SQL_SMALLINT`.
- **Per-mode ordering.** The reference's per-mode ordering is reference-only:
  the sample schema has one key, so the capture cannot distinguish orders and
  no scenario matches row order or values. The backend contract still orders by
  the reference rule for each mode.

## Replay plan

- **`DriverApi` surface.** Add a `foreign_keys(statement, pk_catalog,
  pk_schema, pk_table, fk_catalog, fk_schema, fk_table)` method named after the
  entrypoint (`SQLForeignKeys` → `foreign_keys`), with each filter represented
  by the existing `FilterArg` decoding so a null pointer, a NUL-terminated
  buffer, and an explicit length can be passed.
- **Call decoding.** The handle is `"stmt"`/`"null"`; a null handle goes to the
  driver and returns `SQL_INVALID_HANDLE`. The six filters decode from
  `pkCatalog`/`pkSchema`/`pkTable`/`fkCatalog`/`fkSchema`/`fkTable` (with the
  recorded `*Text`/`*Length`). No result summary is needed: the fixture matches
  only `return`/`sql_state`; the recorded `result` is reference-only. Later
  metadata/fetch steps read the cursor through the existing methods.
- **Registry.** `"SQLForeignKeys"` is added to `KNOWN_CALLS` in
  `test-harness/src/function_baseline_replay.rs` and is deliberately **not** in
  `SUPPORTED_CALLS` in the fixture commit. When the entrypoint lands, add it to
  `SUPPORTED_CALLS` with an `execute_step` arm.
- **`PENDING_REPLAY`.** No explicit entries are added. The 13 flex/portable
  scenarios are auto-pending on the missing replay mapping (the
  `classify_scenario` reason: `SQLForeignKeys` has no replay mapping yet); the
  four `dm` scenarios never replay. The harness tests stay green.
- **Golden list.** When the mapping lands and the 13 scenarios go green, add
  them to `replayable_scenarios_are_the_expected_set` in
  `test-harness/src/function_baseline_replay.rs` in the same commit; that test
  deliberately fails until the new replayable set is acknowledged.
- **Assertions.** `step_matches`; `match` is `["return"]` for every successful
  call and `["return", "sql_state"]` for the `HY009`, `HY090`, `24000`, and
  `HY010` errors. No `result` field is matched.
- **Value policy.** The fixture never pins a row value, rule code, `KEY_SEQ`,
  `FK_NAME`, or `PK_NAME`. The mock and CSV samples expose the sample pair and
  pin their rows in their own test layers.

Per-scenario replay outcome:

| Scenario | Now | After `SQLForeignKeys` lands |
|---|---|---|
| `sql_foreign_keys_pk_table` | pending (no mapping) | green (`SQL_SUCCESS`) |
| `sql_foreign_keys_fk_table` | pending | green |
| `sql_foreign_keys_both_tables` | pending | green |
| `sql_foreign_keys_pk_table_wildcard` | pending | green (successful empty result) |
| `sql_foreign_keys_schema` | pending | green |
| `sql_foreign_keys_schema_no_match` | pending | green (successful empty result) |
| `sql_foreign_keys_catalog` | pending | green |
| `sql_foreign_keys_catalog_no_match` | pending | green (successful empty result) |
| `sql_foreign_keys_no_match` | pending | green (successful empty result) |
| `sql_foreign_keys_open_cursor` | pending | green (`SQL_ERROR`/`24000`) |
| `sql_foreign_keys_after_prepare` | pending | green (`SQLExecute` `HY010`) |
| `sql_foreign_keys_then_metadata` | pending | green (metadata reads the catalog IRD) |
| `sql_foreign_keys_then_fetch` | pending | green (fetch/get-data read the catalog page) |
| `sql_foreign_keys_both_null` | never replays (dm) | never replays; host-only test pins `HY009` |
| `sql_foreign_keys_null_vs_empty` | never replays (dm) | never replays; host-only test pins `HY009` then the empty result |
| `sql_foreign_keys_negative_length` | never replays (dm) | never replays; host-only test pins `HY090` |
| `sql_foreign_keys_null_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |

## Shared-file updates (coder)

Numbers recomputed from the tree on this branch; do not copy them from the
brief.

- **Proto.** `proto/statement.proto`: add `GetForeignKeysRequest` with
  `connection_id`, `statement_id`, optional `pk_catalog`, `pk_schema`,
  `pk_table`, `fk_catalog`, `fk_schema`, `fk_table`, and `max_rows`.
  `proto/driver.proto`: `GetForeignKeysRequest get_foreign_keys = 28;` in the
  request `oneof body` (27 is `get_primary_keys`, 30 is `cancel`). The reply
  reuses `OperationResponse`.
- **Host.** Add the ANSI `SQLForeignKeys` export in `sdk/src/odbc/ffi/` and the
  owning-object method (ADR 0003), mirroring `SQLPrimaryKeys`: validate the
  handle and connection, run the `24000` open-cursor gate, reject both-null
  table names with `HY009` and a negative length other than `SQL_NTS` with
  `HY090`, then `begin_catalog_call`/forward the six filters,
  `install_catalog_result` from the reply's `Result`/`Page`, and clear prepared
  state.
- **Mock and samples.** `test-harness/src/bin/mock_sidecar.rs`: handle the
  `get_foreign_keys` request and add a filtered foreign-key catalog.
  Implement the same request in the Rust, C#, and Java CSV backends (their
  routers and `ISidecarBackend`/`Backend`/`StatementHandler` equivalents),
  returning the 14-column sample pair row.
- **Functions table.** `sdk/src/odbc/functions.rs`: `SQL_API_SQLFOREIGNKEYS = 60`
  is already defined as unsupported; set it to `true`, and add
  `"SQL_API_SQLFOREIGNKEYS"` to the `exported_entrypoints_are_supported` test
  list.
- **Exports.** `sdk/abi-tests/exported-symbols.txt`: add `"SQLForeignKeys"`
  (no W form in this slice). The ABI test
  (`sdk/abi-tests/tests/export_table.rs`) and `scripts/test.ps1` compare the
  actual DLL export table against this shared list in both directions; there is
  no `EXPORTED` array or script export array to grow.
- **Supported-function counts.** `test-harness/tests/connection_get_functions.rs`:
  the comment becomes "57 exported symbols over 40 supported ids" (the
  seventeen W symbols are unchanged) and the `set_bits` assertion goes 41 → 42.
- **Rules and docs that carry the count / remaining list.**
  `.claude/rules/odbc-behavior.md`: add a `SQLForeignKeys` bullet mirroring
  `SQLPrimaryKeys` (sidecar-backed, the six literal filters, the both-null
  `HY009`, the `HY090`, the `24000` gate, the 14 columns, and the prepared-state
  clearing); the `SQLGetFunctions` bullet (39 supported ids / 56 exported
  symbols → 40 / 57); and the `SQLTables` bullet ("Only `SQLForeignKeys`
  remains" → the ANSI function lands and only `SQLForeignKeysW` remains).
  `docs/archive/roadmap.md`: the Phase 5 row adds the ANSI `SQLForeignKeys` to the
  landed list and leaves `SQLForeignKeysW` on the remaining W-list.
  `docs/handoff.md`: remove `SQLForeignKeys` from the "Not implemented" list
  and adjust the replay-count sentence.
- **Wide form.** `SQLForeignKeysW` is a **separate later PR** (remaining
  W-list), not part of this ANSI slice. Do not add its export or
  `SQLGetFunctions` id here.

## Conflicts / pending

- **No reference/capture conflict.** The both-null `HY009`, the single-null
  modes, the literal filter behavior, and the open-cursor `24000` all agree
  between the reference and the capture.
- **`HY009`/`HY090` are DM-produced but the tool records `origin` as
  `driver`.** The messages are `[Microsoft][ODBC Driver Manager] ...` and the
  reference annotates both (DM); the origin heuristic labels any diagnostic
  attached to a valid statement handle as `driver`. The scenarios are
  classified `portability = "dm"` (consistent with the `SQLPrimaryKeys`
  precedent), so the recorded `origin` label does not change replay policy.
- **SQL Server returns wide character columns.** The ten character columns are
  `SQL_WVARCHAR` where the reference says `Varchar`. This is the same character
  family and the reference permits driver-defined metadata; it is not a
  capture/reference conflict.
- **Captured rows are not portable.** SQL Server returns its own catalog
  (`flex_odbc_test`), schema (`dbo`), names (`PK_customers`,
  `FK_orders_customers`), and rule codes. The helper keeps only the sample
  catalog's rows; none of it is matched.
- **Ordering cannot be observed from the capture.** The sample schema has one
  foreign key, so the per-mode ordering is reference-only. The backend contract
  still follows it; no scenario matches order.
- **Pending replay dependency.** The 13 flex/portable scenarios stay
  auto-pending until the host entrypoint, replay mapping, mock, and sample
  backends land. No explicit `PENDING_REPLAY` entry and no `docs/archive/deferred.md`
  entry are added for them (matching the `SQLPrimaryKeys` fixture precedent).
