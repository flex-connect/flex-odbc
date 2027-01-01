# SQLColumnsW (Phase 5)

## Reference

- [SQLColumns function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolumns-function?view=sql-server-ver17)
  (fetched 2026-12-04; source of the digest: the Syntax block, the four
  `NameLength` argument rules, the `CatalogName` "cannot contain a string
  search pattern" rule, the Returns line, the complete Diagnostics/SQLSTATE
  table, and the Comments sections on the result-set order and the eighteen
  columns)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  (fetched 2026-12-04; states count-of-characters vs count-of-bytes, defines
  count-of-characters as WCHAR (16-bit words) for Unicode functions, and lists
  `SQLColumns` among the functions with ANSI and W versions)
- Windows SDK `um/sql.h` (10.0.26100.0) for `SQLWCHAR`, `SQLSMALLINT`,
  `SQLRETURN`, and `SQL_NTS`; `um/sqlext.h` for the catalog SQLSTATEs.

This is a **reference-derived spec**. There is no SQL Server capture for the
wide entrypoint, no `columns_*_w` (or any `SQLColumnsW`) baseline scenario
exists, and CI has no SQL Server, so no `ScenarioDefinition` is added and
`test-data/expected/function-baselines.json` is unchanged. The precedents are
`docs/test-specs/phase-4/sql-columns.md` (the ANSI host behavior this form
mirrors), `docs/test-specs/phase-5/sql-tables-w.md` (the closest wide catalog
entrypoint: `read_wide_filter`, `SQLWCHAR`-counted `NameLength1..4`, null vs
empty, open-cursor gate), and `docs/test-specs/phase-5/sql-describe-col-w.md`
(the WCHAR-counted argument rule). The test of record is the direct-FFI ABI
test `columns_w_through_the_dll`; the capture-based replay set is unchanged.

The target is `SQLColumnsW` only. The ANSI `SQLColumns` is landed
(`sdk/src/odbc/ffi/statement.rs`, line 2095) and is the behavioral template:
it forwards the four filters verbatim in a `get_columns` request and installs
the reply's eighteen-column `Result` and first `Page`. The wide form changes
only the boundary: the four name pointers are `SQLWCHAR *` (UTF-16LE) and
`NameLength1..4` count `SQLWCHAR` (16-bit) units. No protocol frame is added and
the sidecar is unaware of the width.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLColumns(  
     SQLHSTMT       StatementHandle,  
     SQLCHAR *      CatalogName,  
     SQLSMALLINT    NameLength1,  
     SQLCHAR *      SchemaName,  
     SQLSMALLINT    NameLength2,  
     SQLCHAR *      TableName,  
     SQLSMALLINT    NameLength3,  
     SQLCHAR *      ColumnName,  
     SQLSMALLINT    NameLength4);  
```

The wide form `SQLColumnsW` substitutes `SQLWCHAR *` for each of the four name
pointers; the four `NameLength` arguments stay `SQLSMALLINT` and count
`SQLWCHAR` units (see "Unicode argument units").

### Arguments

*StatementHandle* [Input] Statement handle.

*CatalogName* [Input] Catalog name. If a driver supports catalogs for some
tables but not for others, such as when the driver retrieves data from
different DBMSs, an empty string ("") indicates those tables that do not have
catalogs. *CatalogName* cannot contain a string search pattern.

> Note
>
> If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
> *CatalogName* is treated as an identifier and its case is not significant. If
> it is SQL\_FALSE, *CatalogName* is an ordinary argument; it is treated
> literally, and its case is significant.

*NameLength1* [Input] Length in characters of \**CatalogName*.

*SchemaName* [Input] String search pattern for schema names. If a driver
supports schemas for some tables but not for others, such as when the driver
retrieves data from different DBMSs, an empty string ("") indicates those
tables that do not have schemas.

> Note
>
> If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
> *SchemaName* is treated as an identifier and its case is not significant. If
> it is SQL\_FALSE, *SchemaName* is a pattern value argument; it is treated
> literally, and its case is significant.

*NameLength2* [Input] Length in characters of \**SchemaName*.

*TableName* [Input] String search pattern for table names.

> Note
>
> If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
> *TableName* is treated as an identifier and its case is not significant. If
> it is SQL\_FALSE, *TableName* is a pattern value argument; it is treated
> literally, and its case is significant.

*NameLength3* [Input] Length in characters of \**TableName*.

*ColumnName* [Input] String search pattern for column names.

> Note
>
> If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
> *ColumnName* is treated as an identifier and its case is not significant. If
> it is SQL\_FALSE, *ColumnName* is a pattern value argument; it is treated
> literally, and its case is significant.

*NameLength4* [Input] Length in characters of \**ColumnName*.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING, SQL\_ERROR, or
SQL\_INVALID\_HANDLE.

### SQLSTATE

When **SQLColumns** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values typically returned by **SQLColumns**
and explains each one in the context of this function; the notation "(DM)"
precedes the descriptions of SQLSTATEs returned by the Driver Manager. The
return code associated with each SQLSTATE value is SQL\_ERROR, unless noted
otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL\_NO\_DATA, and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL\_NO\_DATA. A cursor was open on the *StatementHandle* but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back because of a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | The SQL\_ATTR\_METADATA\_ID statement attribute was set to SQL\_TRUE, the *CatalogName* argument was a null pointer, and the SQL\_CATALOG\_NAME *InfoType* returns that catalog names are supported. (DM) The SQL\_ATTR\_METADATA\_ID statement attribute was set to SQL\_TRUE, and the *SchemaName*, *TableName*, or *ColumnName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLColumns** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the name length arguments was less than 0 but not equal to SQL\_NTS. |
|  |  | The value of one of the name length arguments exceeded the maximum length value for the corresponding catalog or name. The maximum length of each catalog or name can be obtained by calling **SQLGetInfo** with the *InfoType* values. (See "Comments.") |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A catalog name was specified, and the driver or data source does not support catalogs. A schema name was specified, and the driver or data source does not support schemas. A string search pattern was specified for the schema name, table name, or column name, and the data source does not support search patterns for one or more of those arguments. The combination of the current settings of the SQL\_ATTR\_CONCURRENCY and SQL\_ATTR\_CURSOR\_TYPE statement attributes was not supported by the driver or data source. The SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_VARIABLE, and the SQL\_ATTR\_CURSOR\_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

The two `HY090` rows share one SQLSTATE: the second row's SQLSTATE cell is
blank on the page. Both are `SQL_ERROR`.

### Argument rules (from Arguments and Comments)

- **`CatalogName` is a literal value, not a pattern.** "**CatalogName** cannot
  contain a string search pattern." `SchemaName`, `TableName`, and `ColumnName`
  are "String search pattern" arguments.
- **Empty string for catalog/schema.** "an empty string ("") indicates those
  tables that do not have catalogs" (`CatalogName`), and the analogous
  sentence for `SchemaName`.
- **Result-set order.** "**SQLColumns** returns the results as a standard
  result set, ordered by TABLE\_CAT, TABLE\_SCHEM, TABLE\_NAME, and
  ORDINAL\_POSITION."
- **Result columns.** "The following table lists the columns in the result set.
  Additional columns beyond column 18 (IS\_NULLABLE) can be defined by the
  driver. An application should gain access to driver-specific columns by
  counting down from the end of the result set instead of specifying an
  explicit ordinal position." The eighteen columns are:

| Column name | Columnnumber | Data type | Comments |
| --- | --- | --- | --- |
| TABLE\_CAT | 1 | Varchar | Catalog name; NULL if not applicable. Empty string for tables without catalogs. |
| TABLE\_SCHEM | 2 | Varchar | Schema name; NULL if not applicable. Empty string for tables without schemas. |
| TABLE\_NAME | 3 | Varchar not NULL | Table name. |
| COLUMN\_NAME | 4 | Varchar not NULL | Column name; empty string for an unnamed column. |
| DATA\_TYPE | 5 | Smallint not NULL | Concise ODBC SQL data type. |
| TYPE\_NAME | 6 | Varchar not NULL | Data-source type name. |
| COLUMN\_SIZE | 7 | Integer | Maximum length/digits/bits per the type. |
| BUFFER\_LENGTH | 8 | Integer | Transfer octet length for `SQL_C_DEFAULT`. |
| DECIMAL\_DIGITS | 9 | Smallint | Digits right of the decimal point; NULL where not applicable. |
| NUM\_PREC\_RADIX | 10 | Smallint | 10 or 2; NULL where not applicable. |
| NULLABLE | 11 | Smallint not NULL | `SQL_NO_NULLS` / `SQL_NULLABLE` / `SQL_NULLABLE_UNKNOWN`. |
| REMARKS | 12 | Varchar | Description of the column. |
| COLUMN\_DEF | 13 | Varchar | Default value; NULL when none. |
| SQL\_DATA\_TYPE | 14 | Smallint not NULL | Nonconcise IRD type (datetime/interval family). |
| SQL\_DATETIME\_SUB | 15 | Smallint | Datetime/interval subtype; NULL otherwise. |
| CHAR\_OCTET\_LENGTH | 16 | Integer | Maximum byte length for character/binary; NULL otherwise. |
| ORDINAL\_POSITION | 17 | Integer not NULL | 1-based position in the table. |
| IS\_NULLABLE | 18 | Varchar | "NO"/"YES"; empty string when unknown. |

- **Additional notes from Comments.** "**SQLColumns** can be used to retrieve
  data for all types of items returned by **SQLTables**." "**SQLColumns**
  might not return all columns." The ODBC 3.x result set adds
  CHAR\_OCTET\_LENGTH, COLUMN\_DEF, IS\_NULLABLE, ORDINAL\_POSITION,
  SQL\_DATA\_TYPE, and SQL\_DATETIME\_SUB.

### Unicode argument units

Verbatim from [Unicode Function
Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17):

> For Unicode functions that always return or take strings or length arguments,
> the arguments are passed as count-of-characters. For functions that return
> length information for server data, the display size and precision are
> described in number of characters. When a length (transfer size of the data)
> could refer to string or nonstring data, the length is described in octet
> lengths. For example, **SQLGetInfoW** will still take the length as
> count-of-bytes, but **SQLExecDirectW** will use count-of-characters.
>
> Count-of-characters refers to the number of bytes (octets) for ANSI functions
> and the number of WCHAR (16-bit words) for UNICODE functions. In particular, a
> double-byte character sequence (DBCS) or a multibyte character sequence (MBCS)
> can be composed of multiple bytes. A UTF-16 Unicode character sequence can be
> composed of multiple WCHARs.

`SQLColumns` is in that page's list of functions that support both Unicode (W)
and ANSI (A) versions: "**SQLBrowseConnect** **SQLColAttribute**
**SQLColAttributes** **SQLColumnPrivileges** **SQLColumns** **SQLConnect** ...
".

## Resolved decisions

### 1. `NameLength1..4` count `SQLWCHAR` units (16-bit words), not bytes

The function page defines each as "Length in **characters** of
\**CatalogName*/...". The Unicode page says that for "Unicode functions that
always return or take strings or length arguments, the arguments are passed as
count-of-characters", and that "Count-of-characters refers to ... the number of
WCHAR (16-bit words) for UNICODE functions." `SQLColumnsW` takes only
string/length arguments (there is no server length information and no opaque
transfer-size argument), so it is not the `SQLGetInfoW` count-of-bytes
exception. Therefore:

- Each `NameLengthN` is the `SQLWCHAR` count of the corresponding buffer,
  including or excluding the NUL as the application chooses (a positive length
  selects that many units; `SQL_NTS` scans to the NUL).
- A non-BMP character is a surrogate pair and counts as two units.
- The ANSI form counts bytes in the active code page (its `SQLCHAR` length).

Consequence for the ABI test: `ColumnName` `c%` with `NameLength4 == 2` selects
the four `customers` columns beginning with `c` (`customer_id`, `country`,
`created_at`, `credit_limit`). Had the length been interpreted as bytes, only
the first unit `c` would have been read (a literal `c`, no rows). Step 5 pins
the decision.

### 2. `SQL_NTS` and negative lengths

- `SQL_NTS` (-3) scans to the first NUL unit, bounded by the host's
  `MAX_STRING_UNITS` (524,288 units).
- Any other negative length is `SQL_ERROR`/`HY090` ("(DM) The value of one of
  the name length arguments was less than 0 but not equal to SQL\_NTS"), for a
  non-null name pointer. This mirrors the ANSI host's `read_filter` ->
  `read_string` path exactly.
- A positive length, including 0, selects exactly that many units without
  scanning.
- `NameLength` is `SQLSMALLINT`, so its largest positive value (32,767) is below
  the host's 524,288-unit cap; the reference's second `HY090` row ("exceeded the
  maximum length") is **unreachable** through this ABI and is not tested. The
  ANSI form has the same property against `MAX_STRING_BYTES`.

### 3. Null pointer vs empty string, and the null-pointer length precedence

The ANSI host's `read_filter` checks the pointer first:

```rust
if pointer.is_null() {
    return Ok(None);
}
```

so **a null name pointer ignores its `NameLength` entirely**, including a
negative value. A non-null pointer is read with its length: a positive 0 or an
`SQL_NTS` on an empty buffer yields the empty string.

The wide form must reuse the existing `read_wide_filter` (`statement.rs`, line
1867), which mirrors this order (`read_wide_string` alone returns
`String::new()` for a null pointer and would conflate null with empty):

- null pointer -> `None` (unconstrained), length ignored;
- non-null pointer -> `Some(read_wide_string(pointer, i32::from(length)))`,
  with `DriverError::InvalidLength` -> `HY090`.

Semantics, matching ANSI and the `sql_columns_null_vs_empty` capture:

- All four null -> every sample column (14 rows across `customers` and
  `orders`).
- `TableName` empty (`""`, length 0 or `SQL_NTS`) -> only the empty table name,
  so zero rows for the sample.
- `ColumnName` empty (with or without a table filter) -> only the empty column
  name, so zero rows.
- `CatalogName`/`SchemaName` empty -> only the tables without a
  catalog/schema; the sample's catalog and schema cells are NULL, so zero rows.
- A null pointer with a negative `NameLength` succeeds (unconstrained); a
  non-null pointer with the same negative length is `HY090`.

### 4. Ordered argument reads

The ANSI tuple is evaluated left to right: catalog, schema, table, column. All
four failures post the same `HY090`, so the relative order among the four is
**not observable**; what is observable is:

- `SQL_INVALID_HANDLE` (null, wrong-type, stale/freed, disconnected) precedes
  everything and carries no diagnostic.
- The open-cursor `24000` check precedes the filter reads, so an open cursor
  with a negative name length is `24000`, not `HY090`.
- The filter reads precede the `get_env` lookup (`08001`) and the request, so a
  bad length sends no `get_columns` frame.
- A null pointer suppresses its own length error per argument (item 3), while
  a bad length on any non-null argument still yields `HY090`.

### 5. `HY009` under `SQL_ATTR_METADATA_ID = SQL_TRUE`

`SQL_ATTR_METADATA_ID` is implemented at statement and connection scope (phase
5; `docs/test-specs/phase-5/sql-attributes.md`). Under effective `SQL_FALSE`
(the capture's state) null name pointers are the unconstrained filter and never
`HY009`. Under effective `SQL_TRUE` (resolved by the sidecar: statement
setting, else connection setting, else `SQL_FALSE`) all four names are
identifiers: a null pointer is `HY009` (`CatalogName` included because
`SQL_CATALOG_NAME` returns `"Y"`), nondelimited text is folded uppercase with
trailing spaces removed and case-insensitive matching, `%`/`_` are literal, and
a `"`-delimited string is literal between the delimiters (phase-5 scenario
`wide_metadata_id_true_identifier_semantics`). The wide form mirrors ANSI; no
capture is needed.

### 6. Cursor state: an open cursor is `24000`, before any state change

The ANSI host checks `handles::lock(&stmt.result).is_some()` after clearing
diagnostics and before reading the filters. The reference's `24000` row covers
both "`SQLFetch` was called" and "`SQLFetch` had not been called"; the host
reports `24000` for any open cursor. The open cursor is not replaced or closed.
The wide form must apply the same check at the same point.

### 7. `SQLDisconnect` leaves a disconnected statement, not `08003`

`SQLDisconnect` invalidates the connection's live statement handles (D1), so a
call on a previously live statement is `SQL_INVALID_HANDLE`, never `08003`.
`08003` is not produced by `SQLColumns` in any reachable state (a statement
cannot be allocated without an open connection). The wide form inherits this.

### 8. Result-set handling and truncation are unchanged

`SQLColumnsW` writes no application buffer. A successful call installs the
sidecar reply's eighteen-column `Result` and first `Page` through the same
`install_catalog_result` path as ANSI, so `SQLNumResultCols`, `SQLFetch`,
`SQLGetData`, `SQLBindCol`, `SQLDescribeCol`, `SQLColAttribute`, and
`SQLRowCount` read it exactly as they do after ANSI `SQLColumns`. Truncation is
a `SQLGetData`/`SQLBindCol` concern, not a `SQLColumnsW` concern; no `01004` is
posted by this function. Later pages are fetched through the existing `fetch`
request keyed by `(connection_id, statement_id)`.

### 9. Sidecar mapping is inherited unchanged

- A sidecar rejection is mapped from the operation reply's `sql_state` (empty ->
  `HY000`); the mock's `columns-fail` mode (line 2065) mirrors `tables-fail`.
- An unexpected response (not an `Operation`) is `HY000`.
- A transport failure is `08S01` and shuts the sidecar down.
- A successful reply installs the catalog result; a failure leaves the statement
  idle (`begin_catalog_call` already cleared the query, prepared state, result,
  and IRD before the request).
- `get_env` failing (environment token missing) is `08001`; this is a defensive
  path and is not staged.

### 10. `SQLGetFunctions` id

`SQL_API_SQLCOLUMNS` is **40** (`sdk/src/odbc/functions.rs`, line 103) and is
already `true`. The wide symbol shares id 40 with the ANSI symbol, exactly as
the other wide symbols share their ANSI ids. The supported bitmap and the
individual answers do not change; only the export count and the wide-id comment
in `test-harness/tests/connection_get_functions.rs` need updating.

## Host behavior contract

`SQLColumnsW` mirrors ANSI `SQLColumns`; only the four name pointers and their
lengths change. Validation and call order, checked in this order:

1. **Handle.** `guard_with_handle(SQL_HANDLE_STMT, ...)`; null, wrong-type,
   bogus, or stale/freed token -> `SQL_INVALID_HANDLE`, no diagnostic.
2. **Connection.** Resolve the statement's DBC; a disconnected connection ->
   `SQL_INVALID_HANDLE` (the state `SQLDisconnect` leaves behind, D1). Not
   `08003`.
3. **Clear diagnostics** (`stmt.diags.clear()`).
4. **Open cursor.** A result currently installed on the statement ->
   `SQL_ERROR`/`24000`, before reading any filter or changing state.
5. **Read the four filters**, left to right (catalog, schema, table, column),
   each with `read_wide_filter`: null -> `None`; otherwise `SQL_NTS` scans,
   a negative other than `SQL_NTS` -> `SQL_ERROR`/`HY090` (nothing written,
   no request), a positive length selects that many units.
6. **Environment.** Missing environment -> `SQL_ERROR`/`08001` (defensive).
7. **Begin the catalog call**: clear the prepared query, prior result, row
   count, and IRD (`stmt.begin_catalog_call()`).
8. **Request.** Send `GetColumnsRequest { connection_id, statement_id,
   catalog, schema, table, column, max_rows: PAGE_SIZE }` through the existing
   `get_columns` frame; on success install `Result`/first `Page`
   (`install_catalog_result`); map a failure as in resolved decision 9.

The wide form forwards the decoded UTF-16 filters to the same UTF-8 protobuf
fields the ANSI form fills, so the backend's pattern/value-list semantics and
the mock's `filtered_columns` are unchanged. Unlike `SQLTables`, the fourth
filter is `ColumnName` (no `TableType`), `CatalogName` is a literal value rather
than a pattern, and the result set is the eighteen reference columns (not five).

ANSI parity: for ASCII filters the decoded strings and the installed result
sets are identical. The wide form differs only for non-ASCII filter text, which
the ANSI form receives in the active code page and the wide form receives as
UTF-16.

### SQLSTATEs this slice can produce

- **Produced by `SQLColumnsW`:** `HY090` (a non-null name pointer with a
  negative length other than `SQL_NTS`), `24000` (open cursor), and the
  inherited sidecar states `HY000`, `08S01` (plus a backend-supplied state such
  as `HYT00` in the `columns-fail` mock mode).
- **Return code only:** `SQL_INVALID_HANDLE` (null, wrong-type, stale/freed, or
  disconnected statement), with no diagnostic.
- **Defensive/inherited:** `08001` from the host's environment-unavailable
  mapping.
- **Not produced:** `01000`, `01004`, `40001`, `40003`, `HY001`, `HY008`,
  `HY009` (resolved decision 5), `HY010`, `HY013`, `HY117`, `HYC00`,
  `HYT01`, `IM001`, `IM017`, and `IM018` — no async, cancel,
  suspended-transaction, or catalog-unsupported path exists in this
  host-local/sidecar-backed slice, and the fixture never sets
  `SQL_ATTR_METADATA_ID`, so the `SQL_TRUE` identifier path is the phase-5
  scenario rather than a wide row here. `SQL_STILL_EXECUTING` (a return code,
  not a SQLSTATE) is likewise never returned.

## Scenarios

No `ScenarioDefinition` is added: the sidecar channel already exists and is
captured through ANSI `SQLColumns` (`sql_columns_*`), and no SQL Server capture
exists for the wide entrypoint. Each row is a host/ABI test scenario, classified
for replay. All rows are exercised in
`sdk/abi-tests/tests/catalog.rs::columns_w_through_the_dll`.

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `columns_w_all_filters_null` | Four null pointers return the sample catalog's eighteen columns and all fourteen rows, row count `-1`, and clear diagnostics. | none / portable | ABI 1 |
| `columns_w_matches_ansi` | The wide all-null call installs the same columns and the same (TABLE_NAME, COLUMN_NAME) sequence as ANSI `SQLColumns`. | none / portable | ABI 2 |
| `columns_w_table_filter` | `TableName` `customers` with `SQL_NTS` selects that table's seven columns. | none / portable | ABI 3 |
| `columns_w_column_filter` | `customers` + `ColumnName` `name` selects the one row. | none / portable | ABI 4 |
| `columns_w_length_counts_wchar_units` | `ColumnName` `c%` with `NameLength4` 2 selects four columns, pinning WCHAR-unit counting. | none / portable | ABI 5 |
| `columns_w_column_wildcard` | `ColumnName` `%e%` with `customers` selects the five columns containing `e`. | none / portable | ABI 6 |
| `columns_w_no_match` | An unknown table name is a successful eighteen-column, zero-row result with row count 0. | none / portable | ABI 7 |
| `columns_w_empty_string_vs_null` | Null is unconstrained; `""` for table, column, catalog, or schema matches only the empty name (zero rows). | none / portable | ABI 8 |
| `columns_w_negative_name_length` | Each non-null name pointer with `-5` is `HY090`, installs nothing, and sends no request. | none / portable | ABI 9 |
| `columns_w_null_pointer_ignores_length` | A null pointer with a negative length succeeds and is unconstrained; per-argument null suppresses only its own length error. | none / portable | ABI 10 |
| `columns_w_cursor_state_precedes_length` | An open cursor is `24000` even with a negative length, and the cursor is untouched. | none / portable | ABI 11 |
| `columns_w_clears_prepared_state` | A successful wide catalog call clears the prepared query, so the next `SQLExecute` is `HY010`. | none / portable | ABI 12 |
| `columns_w_forwards_get_columns` | A successful call sends one `request get_columns` frame; a `HY090` call sends none. | none / portable | ABI 13 |
| `columns_w_sidecar_rejection` | A `columns-fail` rejection is mapped to its SQLSTATE (`HYT00`). | none / portable | ABI 14 |
| `columns_w_transport_failure` | A dead sidecar is `08S01`. | none / portable | ABI 15 |
| `columns_w_get_functions_id` | `SQLGetFunctions` reports id 40 supported for the ANSI/wide pair. | none / portable | ABI 16 |
| `columns_w_invalid_handles` | Null, wrong-type, freed, and post-disconnect statements are `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates invalid handles before the driver) | ABI 17 |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change.

## Expected outcomes

The setup connects with `DSN=mock`; the mock's sample catalog is `customers`
(columns `customer_id`, `name`, `country`, `created_at`, `credit_limit`,
`active`, `rating`) and `orders` (`order_id`, `customer_id`, `revenue`,
`order_ts`, `discount_rate`, `quantity`, `paid`) — fourteen columns. The
eighteen result columns are TABLE_CAT through IS_NULLABLE (column 3 is
TABLE_NAME, column 4 is COLUMN_NAME, column 5 is DATA_TYPE). "Rows" are read
with ANSI `SQLGetData` (`SQL_C_CHAR` for text, `SQL_C_SLONG` for DATA_TYPE).

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLColumnsW` | all four null, lengths 0 | `SQL_SUCCESS` | — | 18 columns; 14 rows (`customer_id` first); row count `-1`; no diagnostic |
| `SQLColumns` (ANSI) | all four null | `SQL_SUCCESS` | — | identical 18 columns and 14 (TABLE_NAME, COLUMN_NAME) pairs |
| `SQLColumnsW` | `TableName` `customers`, `SQL_NTS` | `SQL_SUCCESS` | — | 7 rows |
| `SQLColumnsW` | `TableName` `customers` + `ColumnName` `name`, `SQL_NTS` | `SQL_SUCCESS` | — | 1 row: `customers`/`name` |
| `SQLColumnsW` | `TableName` `customers` + `ColumnName` `c%`, `NameLength4` 2 | `SQL_SUCCESS` | — | 4 rows: `customer_id`,`country`,`created_at`,`credit_limit` (WCHAR units) |
| `SQLColumnsW` | `TableName` `customers` + `ColumnName` `%e%`, `SQL_NTS` | `SQL_SUCCESS` | — | 5 rows: `customer_id`,`name`,`created_at`,`credit_limit`,`active` |
| `SQLColumnsW` | `TableName` `no_such_table_xyz`, `SQL_NTS` | `SQL_SUCCESS` | — | 18 columns; no rows; row count 0 |
| `SQLColumnsW` | `TableName` `""`, length 0 or `SQL_NTS` | `SQL_SUCCESS` | — | no rows |
| `SQLColumnsW` | `ColumnName` `""` (with `customers`) | `SQL_SUCCESS` | — | no rows |
| `SQLColumnsW` | `CatalogName` `""` or `SchemaName` `""` | `SQL_SUCCESS` | — | no rows |
| `SQLColumnsW` | each `NameLengthN` `-5` with a non-null pointer | `SQL_ERROR` | `HY090` | nothing installed; no `get_columns` frame |
| `SQLColumnsW` | all pointers null, each length `-5` | `SQL_SUCCESS` | — | 14 rows |
| `SQLColumnsW` | open cursor, `NameLength4` `-5` | `SQL_ERROR` | `24000` | open cursor untouched |
| `SQLColumnsW` | open cursor, valid filters | `SQL_ERROR` | `24000` | open cursor untouched |
| `SQLColumnsW` | after `SQLPrepare`, all filters null | `SQL_SUCCESS` | — | catalog installed; prepared state cleared |
| `SQLExecute` | after the catalog call and `SQLCloseCursor` | `SQL_ERROR` | `HY010` | nothing executed |
| `SQLColumnsW` | `columns-fail`, state `HYT00` | `SQL_ERROR` | `HYT00` | mapped from the operation reply |
| `SQLColumnsW` | `die-after-connect` | `SQL_ERROR` | `08S01` | sidecar shut down |
| `SQLGetFunctions` | id 40 | `SQL_SUCCESS` | — | `SQL_TRUE` |
| `SQLColumnsW` | null / DBC-as-STMT / freed STMT / post-disconnect | `SQL_INVALID_HANDLE` | — | no diagnostic |

## Test plan

### `sdk/abi-tests/tests/catalog.rs::columns_w_through_the_dll`

Mirror `tables_w_through_the_dll` (line 818) and `columns_through_the_dll`
(line 1678): the same `CONFIG_ENV_LOCK`, temporary `driver.properties`,
`mock_sidecar_path()`, `library()`, and cleanup. Add:

- `type ColumnsWFn = unsafe extern "system" fn(SqlHandle, *mut u16, i16, *mut
  u16, i16, *mut u16, i16, *mut u16, i16) -> SqlReturn;` and resolve
  `b"SQLColumnsW\0"`.
- Reuse `wide(text) -> Vec<u16>` (line 974) and `diagnostic_state` (line 986)
  with the existing ANSI `GetDiagRecFn`.
- Resolve the existing `AllocHandleFn`, `FreeHandleFn`, `SetEnvAttrFn`,
  `DriverConnectFn`, `DisconnectFn`, `ColumnsFn` (ANSI), `NumResultColsFn`,
  `FetchFn`, `GetDataFn`, `CloseCursorFn`, `RowCountFn`, `ExecDirectFn`,
  `PrepareFn`, `ExecuteFn`, and `GetFunctionsFn`.
- Set `MOCK_SIDECAR_REPORT` to a file in the temp dir for the frame-count step,
  as `tables_w_through_the_dll` does; the mock logs only `request get_columns`
  (it never echoes the filter values).

Setup: allocate the ENV, set `SQL_ATTR_ODBC_VERSION` to 3, allocate the DBC,
`SQLDriverConnect` with `DSN=mock;` (`SQL_NTS` -3, 128-byte output), allocate
one STMT, and use `wide(...)` buffers for the filters.

1. **All filters null.** `SQLColumnsW(stmt, null, 0, null, 0, null, 0, null,
   0)` -> `SQL_SUCCESS`; `SQLNumResultCols` 18; `SQLFetch` `SQL_SUCCESS` and
   `SQLGetData(4, SQL_C_CHAR, 32)` reports indicator 11 and `customer_id\0`;
   `SQLGetData(5, SQL_C_SLONG)` reports 4 bytes of `4_i32`; read the remaining
   rows by fetching to `SQL_NO_DATA` and asserting fourteen rows and the
   `(TABLE_NAME, COLUMN_NAME)` sequence; `SQLRowCount` `-1`; ANSI
   `SQLGetDiagRec(stmt, 1, ...)` is `SQL_NO_DATA` (diagnostics cleared);
   `SQLCloseCursor` `SQL_SUCCESS`.
2. **ANSI parity.** ANSI `SQLColumns(stmt, null, 0, null, 0, null, 0, null, 0)`
   -> `SQL_SUCCESS`; read the same 18-column count and the same fourteen
   `(TABLE_NAME, COLUMN_NAME)` pairs; close the cursor. Assert equality with
   step 1, then close.
3. **Table filter.** `TableName` = `wide("customers")`, `NameLength3` -3, other
   filters null -> `SQL_SUCCESS`; seven rows, all TABLE_NAME `customers`, first
   COLUMN_NAME `customer_id`; `SQLFetch` then `SQL_NO_DATA`; row count `-1`;
   close.
4. **Column filter.** `TableName` = `wide("customers")`, `ColumnName` =
   `wide("name")`, both `SQL_NTS` -> `SQL_SUCCESS`; exactly one row
   `customers`/`name`. Close.
5. **WCHAR-unit length.** `TableName` = `wide("customers")`, `ColumnName` =
   `wide("c%")`, `NameLength4` **2**, other filters null -> `SQL_SUCCESS`; four
   rows `customer_id`, `country`, `created_at`, `credit_limit`. A byte reading
   would have consumed only the first unit (`c`) and returned zero rows. Close.
6. **Column wildcard.** `TableName` = `wide("customers")`, `ColumnName` =
   `wide("%e%")`, both `SQL_NTS` -> `SQL_SUCCESS`; five rows `customer_id`,
   `name`, `created_at`, `credit_limit`, `active`. Close.
7. **No match.** `TableName` = `wide("no_such_table_xyz")`, `SQL_NTS` ->
   `SQL_SUCCESS`; `SQLNumResultCols` 18; `SQLFetch` `SQL_NO_DATA`;
   `SQLRowCount` 0. Close.
8. **Empty string vs null.** In turn, with the other filters null:
   `TableName` `wide("")` with `NameLength3` 0 -> `SQL_SUCCESS` and zero rows;
   `TableName` `wide("")` with `SQL_NTS` -> zero rows;
   `ColumnName` `wide("")` with `NameLength4` 0 and `TableName` `customers` ->
   zero rows;
   `CatalogName` `wide("")` with `NameLength1` 0 -> zero rows;
   `SchemaName` `wide("")` with `NameLength2` 0 -> zero rows. Each call closes
   its cursor. Then all-null -> fourteen rows again (null is unconstrained),
   then close so the statement is idle for step 9.
9. **Negative lengths.** For each of the four arguments in turn, pass `-5`
   with a non-null `wide("x")` pointer and the others null -> `SQL_ERROR`,
   `diagnostic_state` `HY090`; the statement stays idle (`SQLNumResultCols` ->
   `SQL_ERROR`/`HY010`), proving nothing was installed. Capture the
   `request get_columns` line count before and after and assert it did not
   change.
10. **Null pointer ignores the length.** All four pointers null with every
    `NameLength` set to `-5` -> `SQL_SUCCESS` and fourteen rows. Then a mixed
    case: catalog/schema/column null with `-5`, `TableName` non-null `wide("x")`
    with `-5` -> `SQL_ERROR`/`HY090` (only the non-null argument's length is
    checked). Close after each successful call: a cursor from the first call
    would otherwise make the mixed call `24000` and mask `HY090`.
11. **Cursor state precedes the length.** ANSI `SQLExecDirect` the two-column
    select (`SQL_NTS`) -> `SQL_SUCCESS` (cursor open, nothing fetched);
    `SQLColumnsW` with `NameLength4` `-5` and a non-null pointer -> `SQL_ERROR`,
    `diagnostic_state` `24000`; `SQLNumResultCols` still 2 (the cursor is
    untouched). Repeat with all-null filters -> `SQL_ERROR`/`24000`.
    `SQLCloseCursor` -> `SQL_SUCCESS`.
12. **Prepared state cleared.** ANSI `SQLPrepare` the credit-limit select
    (`SQL_NTS`) -> `SQL_SUCCESS`; `SQLColumnsW` all null -> `SQL_SUCCESS`;
    `SQLCloseCursor` -> `SQL_SUCCESS`; `SQLExecute` -> `SQL_ERROR`,
    `diagnostic_state` `HY010`.
13. **Frames.** With `MOCK_SIDECAR_REPORT` set, count lines equal to
    `"request get_columns"` before and after a successful all-null wide call
    (+1) and after a `-5` column length call (+0). The mock does not echo the
    filter arguments; steps 3-8 are what prove the decoded filters reached the
    backend.
14. **Sidecar rejection.** Set `MOCK_SIDECAR_MODE=columns-fail` and
    `MOCK_SIDECAR_SQLSTATE=HYT00` **before** allocating a second ENV (the mock
    reads its mode at process start), connect a second DBC, allocate a second
    STMT, and call `SQLColumnsW` all null -> `SQL_ERROR`, `diagnostic_state`
    `HYT00`. Free the second STMT/DBC/ENV and remove the two variables.
15. **Transport failure.** Set `MOCK_SIDECAR_MODE=die-after-connect`, allocate
    a third ENV, connect, allocate a STMT, and call -> `SQL_ERROR`,
    `diagnostic_state` `08S01`. Free the handles and remove the variable.
16. **Function id.** ANSI `SQLGetFunctions(dbc, 40, &mut supported)` ->
    `SQL_SUCCESS`, `supported == SQL_TRUE`; the id is shared by both symbols
    and the bitmap is unchanged.
17. **Invalid handles.** `SQLColumnsW(null, ...)` -> `SQL_INVALID_HANDLE`;
    `SQLColumnsW(dbc, ...)` (a DBC token passed as a statement handle) ->
    `SQL_INVALID_HANDLE`; allocate a second STMT, `SQLFreeHandle(STMT, ...)` ->
    `SQL_SUCCESS`, then call -> `SQL_INVALID_HANDLE`; finally `SQLDisconnect`
    the DBC and call on the still-live first STMT -> `SQL_INVALID_HANDLE`.
    No diagnostic is posted; these handles are invalid, so `SQLGetDiagRec`
    cannot be used to read one.

Cleanup: free the live statement only before disconnect (after disconnect the
handle is already invalid), free the DBC and ENV under the lock, and remove
`FLEX_ODBC_CONFIG`, `MOCK_SIDECAR_REPORT`, `MOCK_SIDECAR_MODE`,
`MOCK_SIDECAR_SQLSTATE`.

### Unit tests

None required. No new string helper is expected: the wide filter reader is the
existing `statement.rs::read_wide_filter`, and the underlying
`strings.rs::read_wide_string` tests (`wide_nts_reads_up_to_the_nul`,
`wide_explicit_length_is_honoured`, `wide_null_pointer_is_an_empty_string`,
`wide_explicit_lengths_above_i16_max_are_accepted`,
`wide_negative_length_other_than_nts_is_rejected`,
`wide_non_ascii_round_trips`) already cover the units and error paths. If
implementation needs a new helper, the fixture is frozen: stop and route it
through the architect.

### ANSI tests this spec mirrors

- `test-harness/tests/statement_columns.rs::statement_columns` (all-null 18
  columns, table/column exact and wildcard filters, no match, null vs empty,
  negative length `HY090`, metadata, open cursor `24000`, prepared-state
  clearing, `columns-fail`, stale and disconnected handles) and
  `statement_columns_fetches_more_than_one_page` (the catalog `fetch`
  continuation).
- `sdk/abi-tests/tests/catalog.rs::columns_through_the_dll` (the 18-column
  catalog, table and table+column filters, open-cursor gate, empty result, and
  invalid handles through the DLL).
- Captured replay scenarios (unchanged): `sql_columns_all`, `sql_columns_table`,
  `sql_columns_table_wildcard`, `sql_columns_column`,
  `sql_columns_column_wildcard`, `sql_columns_no_match`,
  `sql_columns_null_vs_empty`, `sql_columns_open_cursor`,
  `sql_columns_after_prepare`, `sql_columns_then_metadata`,
  `sql_columns_then_fetch`, plus the `dm` scenario `sql_columns_null_handle`.

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, `SUPPORTED_CALLS`,
  and `KNOWN_CALLS` are unchanged; the replay runner keeps driving ANSI
  `SQLColumns` only.
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). The
  `replayable_scenarios_are_the_expected_set` list is unchanged.
- Every existing `sql_columns_*` scenario keeps its outcome: the eleven
  flex/portable ones replay green, `sql_columns_null_handle` stays `dm` and is
  never replayed. `SQLColumnsW` does not touch the capture or the ANSI result.
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `set_env_attr_invalid_attribute`, `connect_empty_connection_string`, and
  `diag_rec_iteration` are unchanged.
- The Power BI Import fixture's `SQLColumnsW` probe is recorded in that
  fixture's `knownMissingFunctions`, not as a data-session replay step
  (`docs/archive/deferred.md`, 2026-12-02), so it does not enter the flex/portable set
  with this change.
- Assertions: direct `assert_eq!` in the ABI test for the return code, the
  `SQLNumResultCols`/`SQLFetch`/`SQLGetData`/`SQLRowCount` result shape, the
  `SQLGetFunctions` answer, and untouched state; `diagnostic_state` for
  `HY090`, `24000`, `HYT00`, and `08S01`. No `step_matches` changes.

## Shared-file updates (coder)

- `sdk/abi-tests/exported-symbols.txt`: add `"SQLColumnsW"` beside
  `"SQLColumns"`. `sdk/abi-tests/tests/export_table.rs` compares the actual DLL
  export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` then covers the
  symbol. Add `ColumnsWFn` and
  `columns_w_through_the_dll`.
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/developer/conformance-matrix.md`: title "the 46 exports" -> "the 47 exports"
  (line 1); add a `SQLColumnsW` row after `SQLColumns` (line 59) with UTF-16LE
  filters, `SQLWCHAR`-counted `NameLength1..4`, `CatalogName` as a literal
  (never a pattern) and the three pattern filters, a null pointer as the
  unconstrained filter and `""` matching only the empty name, a negative length
  other than `SQL_NTS` as `HY090`, the open-cursor `24000` gate before the
  length checks, the identical eighteen-column result set, and the inherited
  `HYT00`/`HY000`/`08S01` mapping; reference-derived, ABI
  `columns_w_through_the_dll`. Extend the no-capture note (lines 96-102) from
  ten to eleven wide entrypoints and name `SQLColumnsW`; state that its lengths
  are `SQLWCHAR` units like `SQLTablesW`.
- `docs/handoff.md`: "46 exports" -> 47 (line 29); add `SQLColumnsW` to the
  surface list (line 34) and to both wide lists (lines 37-41); change "ten
  Phase 5 wide entrypoints" to eleven. The replay counts are unchanged.
- `DEVELOPMENT.md`: "the 46 exports" -> 47 (line 176); the ABI test row `29`
  -> `30` (line 144); mention `SQLColumnsW` beside `SQLColumns` in the module
  notes if listed.
- `docs/archive/roadmap.md`: Phase 5 ledger line (line 713) — add `SQLColumnsW` to the
  landed wide list; keep "the remaining wide entrypoints remain".
- `sdk/src/odbc/ffi/mod.rs`: add `SQLColumnsW` to the `statement` re-export
  list.
- `sdk/src/odbc/functions.rs`: **no change.** `SQL_API_SQLCOLUMNS` (40) covers
  both symbols and is already `true`.
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 38)`. Update the comment to "47 exported symbols over
  36 supported ids (the eleven W symbols share ids 6, 7, 8, 11, 19, 40, 41, 45,
  54, 1010, and 1011)".
- `sdk/src/odbc/ffi/statement.rs`: add `SQLColumnsW` beside the ANSI entrypoint
  under `guard_with_handle` + the same handle/connection/cursor/filter order.
  Prefer factoring the shared flow out of `SQLColumns` the way `tables(...)`
  serves both `SQLTables`/`SQLTablesW`, with a `wide` flag selecting
  `read_wide_filter`; otherwise duplicate the checked order. Reuse the existing
  `get_columns` request, `begin_catalog_call`, and `install_catalog_result`. No
  protocol change.
- `.claude/rules/odbc-behavior.md` (outside this spec's edit scope): the
  `SQLColumns` paragraph ends "The ANSI entrypoint only; the wide form is
  Phase 5" and the file says ten wide entrypoints (two places). Update the
  paragraph with `SQLColumnsW` (UTF-16LE filters, `SQLWCHAR`-counted
  `NameLength1..4`, `CatalogName` literal vs the three patterns, null
  unconstrained vs `""` matching only the empty name, negative other than
  `SQL_NTS` `HY090`, open-cursor gate first, the eighteen-column result set)
  and the count/list; route it through the architect if the coder does not own
  that file.

## Conflicts / pending

- **No SQL Server capture exists** for `SQLColumnsW`; the ANSI `sql_columns_*`
  captures and the direct-FFI ABI test are the only oracle. The capture-based
  replay set is unchanged.
- **The function page is silent on the null-pointer rule.** The Arguments
  section states only the empty-string semantics and "cannot contain a string
  search pattern" for `CatalogName`; the reference-only `sql_columns_*`
  captures and the landed ANSI host (`read_filter`) define null as the
  unconstrained filter. The wide form mirrors ANSI; this is a documented
  reference gap, not a capture conflict.
- **`HY009` applies only under effective `SQL_ATTR_METADATA_ID = SQL_TRUE`.**
  The attribute is now supported (phase 5, reference-derived no-capture
  scenarios); the capture and this wide fixture keep the `SQL_FALSE` default,
  where null is the unconstrained filter.
- **`CatalogName` pattern semantics are backend-owned.** The reference says
  `CatalogName` "cannot contain a string search pattern"; the mock has no
  catalog, so a non-null catalog filter (pattern or literal) matches nothing.
  The host forwards the text verbatim and does not interpret it.
- **The mock cannot echo catalog filter arguments.** `MOCK_SIDECAR_REPORT`
  logs only `request get_columns`, so no ABI step asserts the forwarded string
  bytes. The pattern, empty/null, and unit-count steps prove the decoded
  filters reached the backend through their result sets.
- **Non-ASCII filters cannot be positively staged.** The mock's LIKE matcher
  operates on decoded `String`s but the sample catalog names are ASCII, so a
  non-ASCII pattern yields an empty result and cannot prove exact code-point
  round-tripping. The ABI test asserts ASCII text and unit counts; the UTF-16
  decode itself is covered by `strings.rs::wide_non_ascii_round_trips`.
- **A malformed but successful catalog reply is still `HY000`-deferred**
  (`docs/archive/deferred.md`, 2026-12-03, open). There is no mock mode for it; the
  wide form inherits the ANSI gap and is not tested for it here.
- **The `HY090` "maximum length exceeded" row is unreachable** through
  `SQLSMALLINT` lengths (resolved decision 2) and is not tested.
