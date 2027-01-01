# SQLPrimaryKeysW (Phase 5)

## Reference

- [SQLPrimaryKeys function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprimarykeys-function?view=sql-server-ver17)
  (fetched 2026-12-05; source of the digest: the Summary, the Syntax block,
  the three `NameLength` argument rules including the required-`TableName`
  sentence, the Returns line, the complete Diagnostics/SQLSTATE table, and the
  Comments sections on the result-set order and the six columns)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  (fetched 2026-12-05; states count-of-characters vs count-of-bytes, defines
  count-of-characters as WCHAR (16-bit words) for Unicode functions, and lists
  `SQLPrimaryKeys` among the functions with ANSI and W versions)
- Windows SDK `um/sql.h` (10.0.26100.0) for `SQLWCHAR`, `SQLSMALLINT`,
  `SQLRETURN`, and `SQL_NTS`; `um/sqlext.h` for catalog SQLSTATEs.

This is a **reference-derived spec**. There is no SQL Server capture for the
wide entrypoint (`SQLPrimaryKeysW` is in the Power BI Import fixture's
`knownMissingFunctions`), the SQL Server ANSI driver exports no W entrypoint,
and CI has no SQL Server, so no `ScenarioDefinition` is added and
`test-data/expected/function-baselines.json`, `REQUIRED_SCENARIOS`, and
`test-data/expected/*` are unchanged. The precedents are
`docs/test-specs/phase-4/sql-primary-keys.md` (the ANSI behavior this form
mirrors, including its wide-form note), `docs/test-specs/phase-5/sql-columns-w.md`
(the closest wide catalog entrypoint and the spec shape), and
`docs/test-specs/phase-5/sql-tables-w.md` (`read_wide_filter`,
`SQLWCHAR`-counted `NameLength1..4`, null vs empty, open-cursor gate). The test
of record is the direct-FFI ABI test `primary_keys_w_through_the_dll`; the
capture-based replay set is unchanged.

The target is `SQLPrimaryKeysW` only. The ANSI `SQLPrimaryKeys` is landed
(`sdk/src/odbc/ffi/statement.rs`, line 2463, shared body at line 2330) and is
the behavioral template: it validates the handle and connection, runs the
open-cursor gate, reads the three literal filters, forwards them in a
`get_primary_keys` request, and installs the reply's six-column `Result` and
first `Page`. The wide form changes only the boundary: the three name pointers
are `SQLWCHAR *` (UTF-16LE) and `NameLength1..3` count `SQLWCHAR` (16-bit)
units. No protocol frame is added and the sidecar is unaware of the width.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Summary

**SQLPrimaryKeys** returns the column names that make up the primary key for a
table. The driver returns the information as a result set. This function does
not support returning primary keys from multiple tables in a single call.

### Syntax

```cpp
SQLRETURN SQLPrimaryKeys(  
     SQLHSTMT       StatementHandle,  
     SQLCHAR *      CatalogName,  
     SQLSMALLINT    NameLength1,  
     SQLCHAR *      SchemaName,  
     SQLSMALLINT    NameLength2,  
     SQLCHAR *      TableName,  
     SQLSMALLINT    NameLength3);  
```

The wide form `SQLPrimaryKeysW` substitutes `SQLWCHAR *` for each of the three
name pointers; the three `NameLength` arguments stay `SQLSMALLINT` and count
`SQLWCHAR` units (see "Unicode argument units").

### Arguments

*StatementHandle* [Input] Statement handle.

*CatalogName* [Input] Catalog name. If a driver supports catalogs for some
tables but not for others, such as when the driver retrieves data from
different DBMSs, an empty string ("") denotes those tables that do not have
catalogs. *CatalogName* cannot contain a string search pattern.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*CatalogName* is treated as an identifier and its case is not significant. If
it is SQL\_FALSE, *CatalogName* is an ordinary argument; it is treated
literally, and its case is significant. For more information, see [Arguments
in Catalog Functions](../develop-app/arguments-in-catalog-functions).

*NameLength1* [Input] Length in characters of \**CatalogName*.

*SchemaName* [Input] Schema name. If a driver supports schemas for some tables
but not for others, such as when the driver retrieves data from different
DBMSs, an empty string ("") denotes those tables that do not have schemas.
*SchemaName* cannot contain a string search pattern.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*SchemaName* is treated as an identifier and its case is not significant. If
it is SQL\_FALSE, *SchemaName* is an ordinary argument; it is treated
literally, and its case is not significant.

*NameLength2* [Input] Length in characters of \**SchemaName*.

*TableName* [Input] Table name. This argument cannot be a null pointer.
*TableName* cannot contain a string search pattern.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*TableName* is treated as an identifier and its case is not significant. If it
is SQL\_FALSE, *TableName* is an ordinary argument; it is treated literally,
and its case is not significant.

*NameLength3* [Input] Length in characters of \**TableName*.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING, SQL\_ERROR, or
SQL\_INVALID\_HANDLE.

### SQLSTATE

When **SQLPrimaryKeys** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLPrimaryKeys** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL\_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | (DM) A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called. A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | (DM) The *TableName* argument was a null pointer. The SQL\_ATTR\_METADATA\_ID statement attribute was set to SQL\_TRUE, the *CatalogName* argument was a null pointer, and **SQLGetInfo** with the SQL\_CATALOG\_NAME information type returns that catalog names are supported. (DM) The SQL\_ATTR\_METADATA\_ID statement attribute was set to SQL\_TRUE, and the *SchemaName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLPrimaryKeys** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the name length arguments was less than 0 but not equal to SQL\_NTS, and the associated name argument is not a null pointer. The value of one of the name length arguments exceeded the maximum length value for the corresponding name. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A catalog was specified, and the driver or data source does not support catalogs. A schema was specified and the driver or data source does not support schemas. The combination of the current settings of the SQL\_ATTR\_CONCURRENCY and SQL\_ATTR\_CURSOR\_TYPE statement attributes was not supported by the driver or data source. The SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_VARIABLE, and the SQL\_ATTR\_CURSOR\_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The timeout period expired before the data source returned the requested result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

The two `HY090` rows share one SQLSTATE: the second row has no separate
SQLSTATE cell. Both are `SQL_ERROR`.

### Argument rules (from Arguments and Comments)

- **All three names are literal values, not search patterns.** `CatalogName`,
  `SchemaName`, and `TableName` each "cannot contain a string search pattern."
  `%` and `_` match themselves.
- **`TableName` is required.** "This argument cannot be a null pointer." The
  reference's `HY009` row: "(DM) The *TableName* argument was a null pointer."
- **Empty string for catalog/schema.** "an empty string ("") denotes those
  tables that do not have catalogs" (`CatalogName`), and the analogous sentence
  for `SchemaName`.
- **`SQL_ATTR_METADATA_ID` is implemented** at statement and connection scope
  (phase 5; `docs/test-specs/phase-5/sql-attributes.md`), default `SQL_FALSE`.
  "If it is SQL\_FALSE, *CatalogName* is an ordinary argument; it is treated
  literally" (the same for `SchemaName`/`TableName`); under `SQL_TRUE` all three
  are identifiers and a null pointer is `HY009`.
- **Result-set order.** "**SQLPrimaryKeys** returns the results as a standard
  result set, ordered by TABLE\_CAT, TABLE\_SCHEM, TABLE\_NAME, and
  KEY\_SEQ."
- **Result columns.** "Additional columns beyond column 6 (PK\_NAME) can be
  defined by the driver. An application should gain access to driver-specific
  columns by counting down from the end of the result set rather than
  specifying an explicit ordinal position." The six columns are:

| Column name | Column number | Data type | Comments |
| --- | --- | --- | --- |
| TABLE\_CAT (ODBC 1.0) | 1 | Varchar | Primary key table catalog name; NULL if not applicable to the data source. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have catalogs. |
| TABLE\_SCHEM (ODBC 1.0) | 2 | Varchar | Primary key table schema name; NULL if not applicable to the data source. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have schemas. |
| TABLE\_NAME (ODBC 1.0) | 3 | Varchar not NULL | Primary key table name. |
| COLUMN\_NAME (ODBC 1.0) | 4 | Varchar not NULL | Primary key column name. The driver returns an empty string for a column that does not have a name. |
| KEY\_SEQ (ODBC 1.0) | 5 | Smallint not NULL | Column sequence number in key (starting with 1). |
| PK\_NAME (ODBC 2.0) | 6 | Varchar | Primary key name. NULL if not applicable to the data source. |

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

`SQLPrimaryKeys` is in that page's list of functions that support both Unicode
(W) and ANSI (A) versions: "**... SQLPrepare** **SQLPrimaryKeys**
**SQLProcedureColumns** **SQLProcedures** ...".

## Resolved decisions

### 1. `NameLength1..3` count `SQLWCHAR` units (16-bit words), not bytes

The function page defines each as "Length in **characters** of
\**CatalogName*/...". The Unicode page says that for "Unicode functions that
always return or take strings or length arguments, the arguments are passed as
count-of-characters", and that "Count-of-characters refers to ... the number of
WCHAR (16-bit words) for UNICODE functions." `SQLPrimaryKeysW` takes only
string/length arguments (there is no server length information and no opaque
transfer-size argument), so it is not the `SQLGetInfoW` count-of-bytes
exception. Therefore:

- Each `NameLengthN` is the `SQLWCHAR` count of the corresponding buffer,
  including or excluding the NUL as the application chooses (a positive length
  selects that many units; `SQL_NTS` scans to the NUL).
- A non-BMP character is a surrogate pair and counts as two units.
- The ANSI form counts bytes in the active code page (its `SQLCHAR` length).

Consequence for the ABI test: `TableName` `customers` with `NameLength3 == 9`
selects the table's one key row. Had the length been interpreted as bytes, only
the first four units (`cust`) would have been read (an unknown table, zero
rows). The literal `c%` probe cannot pin the unit count here (both `c` and `c%`
are literal and match nothing), so step 4 uses the explicit nine-unit name.

### 2. `SQL_NTS` and negative lengths

- `SQL_NTS` (-3) scans to the first NUL unit, bounded by the host's
  `MAX_STRING_UNITS` (524,288 units).
- Any other negative length is `SQL_ERROR`/`HY090` ("(DM) The value of one of
  the name length arguments was less than 0 but not equal to SQL\_NTS, and the
  associated name argument is not a null pointer"), for a non-null name
  pointer. The wide form reuses `statement.rs::read_wide_filter` ->
  `strings.rs::read_wide_string`, mirroring the ANSI host's `read_filter` path.
- A positive length, including 0, selects exactly that many units without
  scanning.
- `NameLength` is `SQLSMALLINT`, so its largest positive value (32,767) is below
  the host's 524,288-unit cap; the reference's second `HY090` row ("exceeded the
  maximum length") is **unreachable** through this ABI and is not tested. The
  ANSI form has the same property.

### 3. Null pointer vs empty string, and the required `TableName`

The ANSI host's `read_filter` checks the pointer first:

```rust
if pointer.is_null() {
    return Ok(None);
}
```

so **a null `CatalogName`/`SchemaName` pointer ignores its `NameLength`
entirely**, including a negative value. A non-null pointer is read with its
length: a positive 0 or an `SQL_NTS` on an empty buffer yields the empty string.

`TableName` is the exception: the reference says it "cannot be a null pointer",
and the landed ANSI host checks `table_name.is_null()` **before** reading its
length. The wide form must reuse `read_wide_filter` for catalog/schema and the
same required check for `TableName`:

- `CatalogName`/`SchemaName` null -> `None` (unconstrained), length ignored.
- `CatalogName`/`SchemaName` non-null -> `Some(read_wide_string(pointer,
  i32::from(length)))`, with `DriverError::InvalidLength` -> `HY090`.
- `TableName` null -> `SQL_ERROR`/`HY009`, whatever its `NameLength`; the
  table length is not read.
- `TableName` non-null -> `read_wide_filter`; a non-negative length selects
  that text (including ""), a negative other than `SQL_NTS` is `HY090`.

Semantics in the mock sample catalog: `customers` and `orders` each have one
key row with a NULL catalog/schema.

- All three null -> `HY009` (the required table), not an unfiltered list.
- `TableName` empty (`""`, length 0 or `SQL_NTS`) -> only the empty table name,
  so zero rows.
- `CatalogName`/`SchemaName` empty -> the mock models the sample's catalog and
  schema as NULL, so any non-null filter yields zero rows (see "Conflicts /
  pending").
- A null catalog/schema pointer with a negative `NameLength` succeeds
  (unconstrained); a non-null pointer with the same negative length is
  `HY090`.

### 4. Ordered argument reads

The ANSI operation is evaluated left to right, with the required check between
the schema read and the table read: catalog, schema, `TableName` null,
table. All length failures post the same `HY090`, so the relative order among
the three length checks is **not observable**; what is observable is:

- `SQL_INVALID_HANDLE` (null, wrong-type, stale/freed, disconnected) precedes
  everything and carries no diagnostic.
- The open-cursor `24000` check precedes the filter reads and the required
  `TableName` check, so an open cursor with a null table is `24000`, not
  `HY009`.
- The catalog read precedes the required `TableName` check, so a non-null
  catalog with a negative length and a null table is `HY090`, not `HY009`.
- The `TableName` null check precedes reading its length, so a null table with
  `NameLength3` -5 is `HY009`, not `HY090`.
- The filter reads precede the `get_env` lookup (`08001`) and the request, so a
  bad length or a null table sends no `get_primary_keys` frame.
- A null catalog/schema suppresses its own length error; a bad length on a
  non-null argument still yields `HY090`.

### 5. `HY009`: the required `TableName` and the `SQL_TRUE` identifier clauses

Unlike `SQLTables`/`SQLColumns`, `HY009` is **produced by this host** for a
null `TableName`, matching the reference's "(DM) The *TableName* argument was
a null pointer" row and the ANSI capture (`sql_primary_keys_all`,
`sql_primary_keys_null_vs_empty`). `SQL_ATTR_METADATA_ID` is implemented at
statement and connection scope (phase 5; the sidecar resolves statement
setting, else connection setting, else `SQL_FALSE`), so under effective
`SQL_TRUE` all three names are identifiers and a null
`CatalogName`/`SchemaName` is also `HY009` (`CatalogName` included because
`SQL_CATALOG_NAME` returns `"Y"`). Those paths are reference-derived phase-5
scenarios (`primary_keys_metadata_id_true_*`,
`wide_metadata_id_true_identifier_semantics`); this wide fixture keeps the
captured `SQL_FALSE` default, and the wide form mirrors ANSI.

The phase-4 capture classified `HY009` as `flex/dm` because the SQL Server
Driver Manager screened the null table before the driver; the direct-FFI wide
test calls the DLL and the host itself returns the same `SQL_ERROR`/`HY009`.
This is the same producer difference documented for `HY090` in the ANSI
capture, not a behavior conflict.

### 6. Cursor state: an open cursor is `24000`, before any state change

The ANSI host checks `handles::lock(&stmt.result).is_some()` after clearing
diagnostics and before reading the filters or the required table. The
reference's `24000` row covers both "`SQLFetch` was called" and "`SQLFetch` had
not been called"; the host reports `24000` for any open cursor. The open
cursor is not replaced or closed. The wide form must apply the same check at
the same point.

### 7. `SQLDisconnect` leaves a disconnected statement, not `08003`

`SQLDisconnect` invalidates the connection's live statement handles (D1), so a
call on a previously live statement is `SQL_INVALID_HANDLE`, never `08003`.
`08003` is not produced by `SQLPrimaryKeys` in any reachable state (a statement
cannot be allocated without an open connection). The wide form inherits this.

### 8. Result-set handling and truncation are unchanged

`SQLPrimaryKeysW` writes no application buffer. A successful call installs the
sidecar reply's six-column `Result` and first `Page` through the same
`install_catalog_result` path as ANSI, so `SQLNumResultCols`, `SQLFetch`,
`SQLGetData`, `SQLBindCol`, `SQLDescribeCol`, `SQLColAttribute`, and
`SQLRowCount` read it exactly as they do after ANSI `SQLPrimaryKeys`.
Truncation is a `SQLGetData`/`SQLBindCol` concern, not a `SQLPrimaryKeysW`
concern; no `01004` is posted by this function. Later pages are fetched through
the existing `fetch` request keyed by `(connection_id, statement_id)`.

### 9. Sidecar mapping is inherited unchanged

- A sidecar rejection is mapped from the operation reply's `sql_state` (empty ->
  `HY000`); the mock's `primary-keys-fail` mode mirrors `tables-fail`.
- An unexpected response (not an `Operation`) is `HY000`.
- A transport failure is `08S01` and shuts the sidecar down.
- A successful reply installs the catalog result; a failure leaves the statement
  idle (`begin_catalog_call` already cleared the query, prepared state, result,
  and IRD before the request).
- `get_env` failing (environment token missing) is `08001`; this is a defensive
  path and is not staged.

### 10. `SQLGetFunctions` id

`SQL_API_SQLPRIMARYKEYS` is **65** (`sdk/src/odbc/functions.rs`, line 131) and is
already `true`. The wide symbol shares id 65 with the ANSI symbol, exactly as
the other wide symbols share their ANSI ids. The supported bitmap and the
individual answers do not change; only the export count and the wide-id comment
in `test-harness/tests/connection_get_functions.rs` need updating.

## Host behavior contract

`SQLPrimaryKeysW` mirrors ANSI `SQLPrimaryKeys`; only the three name pointers
and their lengths change. Validation and call order, checked in this order:

1. **Handle.** `guard_with_handle(SQL_HANDLE_STMT, ...)`; null, wrong-type,
   bogus, or stale/freed token -> `SQL_INVALID_HANDLE`, no diagnostic.
2. **Connection.** Resolve the statement's DBC; a disconnected connection ->
   `SQL_INVALID_HANDLE` (the state `SQLDisconnect` leaves behind, D1). Not
   `08003`.
3. **Clear diagnostics** (`stmt.diags.clear()`).
4. **Open cursor.** A result currently installed on the statement ->
   `SQL_ERROR`/`24000`, before reading any filter or changing state.
5. **Read catalog and schema**, left to right, each with `read_wide_filter`:
   null -> `None`; otherwise `SQL_NTS` scans, a negative other than `SQL_NTS` ->
   `SQL_ERROR`/`HY090` (nothing written, no request), a positive length selects
   that many units.
6. **Required table.** A null `TableName` pointer -> `SQL_ERROR`/`HY009`
   (before its length is read); otherwise `read_wide_filter` -> `HY090` on a
   negative length other than `SQL_NTS`.
7. **Environment.** Missing environment -> `SQL_ERROR`/`08001` (defensive).
8. **Begin the catalog call**: clear the prepared query, prior result, row
   count, and IRD (`stmt.begin_catalog_call()`).
9. **Request.** Send `GetPrimaryKeysRequest { connection_id, statement_id,
   catalog, schema, table, max_rows: PAGE_SIZE }` through the existing
   `get_primary_keys` frame; on success install `Result`/first `Page`
   (`install_catalog_result`); map a failure as in resolved decision 9.

The wide form forwards the decoded UTF-16 filters to the same UTF-8 protobuf
fields the ANSI form fills (`catalog`/`schema` optional, `table` required), so
the backend's literal-value semantics and the mock's `filtered_primary_keys`
are unchanged.

### SQLSTATEs this slice can produce

- **Produced by `SQLPrimaryKeysW`:** `HY090` (a non-null name pointer with a
  negative length other than `SQL_NTS`), `HY009` (a null `TableName`), `24000`
  (open cursor), and the inherited sidecar states `HY000`, `08S01` (plus a
  backend-supplied state such as `HYT00` in the `primary-keys-fail` mock mode).
- **Return code only:** `SQL_INVALID_HANDLE` (null, wrong-type, stale/freed, or
  disconnected statement), with no diagnostic.
- **Defensive/inherited:** `08001` from the host's environment-unavailable
  mapping.
- **Not produced:** `01000`, `01004`, `40001`, `40003`, `HY001`, `HY008`,
  `HY010`, `HY013`, `HY117`, `HYC00`, `HYT01`, `IM001`, `IM017`, and `IM018` —
  no async, cancel, suspended-transaction, or catalog-unsupported path exists
  in this host-local/sidecar-backed slice, and the fixture never sets
  `SQL_ATTR_METADATA_ID`, so the `SQL_TRUE` identifier path is the phase-5
  scenario rather than a wide row here. `SQL_STILL_EXECUTING` (a return code,
  not a SQLSTATE) is likewise never returned.

## Scenarios

No `ScenarioDefinition` is added: the sidecar channel already exists and is
captured through ANSI `SQLPrimaryKeys` (`sql_primary_keys_*`), and no SQL Server
capture exists for the wide entrypoint. Each row is a host/ABI test scenario,
classified for replay. All rows are exercised in
`sdk/abi-tests/tests/catalog.rs::primary_keys_w_through_the_dll`.

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `primary_keys_w_table` | `TableName` `customers` returns the six reference columns and the one key row (`customer_id`, `KEY_SEQ` 1, `PK_customers`), row count `-1`, and clear diagnostics. | none / portable | ABI 1 |
| `primary_keys_w_matches_ansi` | The wide call installs the same six columns and the same key row as ANSI `SQLPrimaryKeys`. | none / portable | ABI 2 |
| `primary_keys_w_orders` | `TableName` `orders` returns its key row (`order_id`, `PK_orders`). | none / portable | ABI 3 |
| `primary_keys_w_length_counts_wchar_units` | `TableName` `customers` with `NameLength3` 9 selects the one row, pinning `SQLWCHAR`-unit counting. | none / portable | ABI 4 |
| `primary_keys_w_literal_not_pattern` | `TableName` `c%` (and `customer_`) match nothing, proving a literal value rather than a search pattern. | none / portable | ABI 5 |
| `primary_keys_w_no_match` | An unknown table name is a successful six-column, zero-row result with row count 0. | none / portable | ABI 6 |
| `primary_keys_w_empty_string_vs_null` | A null `TableName` is `HY009`; `""` is a literal empty name (zero rows); a null catalog/schema is unconstrained. | none / portable | ABI 7 |
| `primary_keys_w_catalog_schema_forwarded` | Non-null catalog/schema filters (including `""`) are forwarded and match nothing in the sample; null is unconstrained. | none / portable | ABI 8 |
| `primary_keys_w_required_table_null` | A null `TableName` is `HY009`; the null check precedes its length read but follows the catalog/schema reads. | none / portable | ABI 9 |
| `primary_keys_w_negative_name_length` | Each non-null name pointer with `-5` is `HY090`, installs nothing, and sends no request. | none / portable | ABI 10 |
| `primary_keys_w_null_pointer_ignores_length` | A null catalog/schema with a negative length succeeds and is unconstrained; a null `TableName` with a negative length is `HY009`. | none / portable | ABI 11 |
| `primary_keys_w_cursor_state_precedes_length` | An open cursor is `24000` even with a null table or a negative length, and the cursor is untouched. | none / portable | ABI 12 |
| `primary_keys_w_clears_prepared_state` | A successful wide catalog call clears the prepared query, so the next `SQLExecute` is `HY010`. | none / portable | ABI 13 |
| `primary_keys_w_forwards_get_primary_keys` | A successful call sends one `request get_primary_keys` frame; a `HY090` or `HY009` call sends none. | none / portable | ABI 14 |
| `primary_keys_w_sidecar_rejection` | A `primary-keys-fail` rejection is mapped to its SQLSTATE (`HYT00`). | none / portable | ABI 15 |
| `primary_keys_w_transport_failure` | A dead sidecar is `08S01`. | none / portable | ABI 16 |
| `primary_keys_w_get_functions_id` | `SQLGetFunctions` reports id 65 supported for the ANSI/wide pair. | none / portable | ABI 17 |
| `primary_keys_w_invalid_handles` | Null, wrong-type, freed, and post-disconnect statements are `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates invalid handles before the driver) | ABI 18 |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change.

## Expected outcomes

The setup connects with `DSN=mock`; the mock's sample catalog has two primary
keys: `customers.customer_id` (`PK_customers`) and `orders.order_id`
(`PK_orders`), each `KEY_SEQ` 1, with NULL `TABLE_CAT`/`TABLE_SCHEM`. The six
columns are TABLE_CAT, TABLE_SCHEM, TABLE_NAME, COLUMN_NAME, KEY_SEQ, PK_NAME
(character columns `SQL_WVARCHAR`, `KEY_SEQ` `SQL_SMALLINT`). Rows are read
with ANSI `SQLGetData` (`SQL_C_CHAR` for text, `SQL_C_SLONG` for `KEY_SEQ`);
NULL cells report `SQL_NULL_DATA`.

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLPrimaryKeysW` | `TableName` `customers`, `SQL_NTS`; catalog/schema null | `SQL_SUCCESS` | — | 6 columns; 1 row: cat/schem NULL, `customers`, `customer_id`, `KEY_SEQ` 1, `PK_customers`; row count `-1`; no diagnostic |
| `SQLPrimaryKeys` (ANSI) | `TableName` `customers`, `SQL_NTS` | `SQL_SUCCESS` | — | identical 6 columns and key row |
| `SQLPrimaryKeysW` | `TableName` `orders`, `SQL_NTS` | `SQL_SUCCESS` | — | 1 row: `orders`, `order_id`, `KEY_SEQ` 1, `PK_orders` |
| `SQLPrimaryKeysW` | `TableName` `customers`, `NameLength3` 9 | `SQL_SUCCESS` | — | 1 row `customers`/`customer_id` (WCHAR units; a byte reading would read `cust`, zero rows) |
| `SQLPrimaryKeysW` | `TableName` `c%`, `SQL_NTS` | `SQL_SUCCESS` | — | 6 columns; no rows; row count 0 (literal; a pattern reading would match `customers`) |
| `SQLPrimaryKeysW` | `TableName` `customer_`, `SQL_NTS` | `SQL_SUCCESS` | — | no rows (literal `_`; a pattern reading would match `customers`) |
| `SQLPrimaryKeysW` | `TableName` `no_such_table_xyz`, `SQL_NTS` | `SQL_SUCCESS` | — | 6 columns; no rows; row count 0 |
| `SQLPrimaryKeysW` | `TableName` `""`, length 0 or `SQL_NTS` | `SQL_SUCCESS` | — | no rows |
| `SQLPrimaryKeysW` | `TableName` null, catalog/schema null | `SQL_ERROR` | `HY009` | nothing installed; no `get_primary_keys` frame |
| `SQLPrimaryKeysW` | `TableName` null, `NameLength3` -5 | `SQL_ERROR` | `HY009` | the null check precedes its length read |
| `SQLPrimaryKeysW` | `CatalogName` `"x"` with `-5`, `TableName` null | `SQL_ERROR` | `HY090` | the catalog read precedes the required-table check |
| `SQLPrimaryKeysW` | each non-null name pointer with `-5` | `SQL_ERROR` | `HY090` | nothing installed; no `get_primary_keys` frame |
| `SQLPrimaryKeysW` | catalog/schema null with `-5`, `TableName` `customers` `SQL_NTS` | `SQL_SUCCESS` | — | 1 row (null ignores length) |
| `SQLPrimaryKeysW` | `CatalogName` `""` or `SchemaName` `""` (or `flex_odbc_test`/`dbo`) | `SQL_SUCCESS` | — | no rows (the sample has no catalog/schema) |
| `SQLPrimaryKeysW` | open cursor, `TableName` null | `SQL_ERROR` | `24000` | open cursor untouched (gate precedes `HY009`) |
| `SQLPrimaryKeysW` | open cursor, `NameLength3` -5 | `SQL_ERROR` | `24000` | open cursor untouched (gate precedes `HY090`) |
| `SQLPrimaryKeysW` | after `SQLPrepare`, `TableName` `customers` | `SQL_SUCCESS` | — | catalog installed; prepared state cleared |
| `SQLExecute` | after the catalog call and `SQLCloseCursor` | `SQL_ERROR` | `HY010` | nothing executed |
| `SQLPrimaryKeysW` | `primary-keys-fail`, state `HYT00` | `SQL_ERROR` | `HYT00` | mapped from the operation reply |
| `SQLPrimaryKeysW` | `die-after-connect` | `SQL_ERROR` | `08S01` | sidecar shut down |
| `SQLGetFunctions` | id 65 | `SQL_SUCCESS` | — | `SQL_TRUE` |
| `SQLPrimaryKeysW` | null / DBC-as-STMT / freed STMT / post-disconnect | `SQL_INVALID_HANDLE` | — | no diagnostic |

## Test plan

### `sdk/abi-tests/tests/catalog.rs::primary_keys_w_through_the_dll`

Mirror `primary_keys_through_the_dll` (line 1920) and
`columns_w_through_the_dll`: the same `CONFIG_ENV_LOCK`, temporary
`driver.properties`, `mock_sidecar_path()`, `library()`, and cleanup. Add:

- `type PrimaryKeysWFn = unsafe extern "system" fn(SqlHandle, *mut u16, i16,
  *mut u16, i16, *mut u16, i16) -> SqlReturn;` and resolve
  `b"SQLPrimaryKeysW\0"`.
- Reuse `wide(text) -> Vec<u16>` (line 974) and `diagnostic_state` (line
  986) with the existing ANSI `GetDiagRecFn`.
- Resolve the existing `AllocHandleFn`, `FreeHandleFn`, `SetEnvAttrFn`,
  `DriverConnectFn`, `DisconnectFn`, `PrimaryKeysFn` (ANSI),
  `NumResultColsFn`, `DescribeColFn`, `FetchFn`, `GetDataFn`, `CloseCursorFn`,
  `RowCountFn`, `ExecDirectFn`, `PrepareFn`, `ExecuteFn`, and
  `GetFunctionsFn`.
- Set `MOCK_SIDECAR_REPORT` to a file in the temp dir for the frame-count step;
  the mock logs only `request get_primary_keys` (it never echoes the filter
  values).

Setup: allocate the ENV, set `SQL_ATTR_ODBC_VERSION` to 3, allocate the DBC,
`SQLDriverConnect` with `DSN=mock;` (`SQL_NTS` -3, 128-byte output), allocate
one STMT, and use `wide(...)` buffers for the filters.

1. **`customers`.** `SQLPrimaryKeysW(stmt, null, 0, null, 0,
   wide("customers"), -3)` -> `SQL_SUCCESS`; `SQLNumResultCols` 6;
   `SQLDescribeCol` 1-6 reports `TABLE_CAT`, `TABLE_SCHEM`, `TABLE_NAME`,
   `COLUMN_NAME`, `KEY_SEQ`, `PK_NAME`; `SQLFetch` `SQL_SUCCESS`;
   `SQLGetData(1, SQL_C_CHAR, ...)` and `SQLGetData(2, ...)` report
   `SQL_NULL_DATA`; `SQLGetData(3, ...)` reports indicator 9 and `customers\0`;
   `SQLGetData(4, ...)` reports 11 and `customer_id\0`;
   `SQLGetData(5, SQL_C_SLONG, ...)` reports 4 bytes of `1_i32`;
   `SQLGetData(6, ...)` reports 12 and `PK_customers\0`; the next `SQLFetch` is
   `SQL_NO_DATA`; `SQLRowCount` `-1`; ANSI `SQLGetDiagRec(stmt, 1, ...)` is
   `SQL_NO_DATA` (diagnostics cleared); `SQLCloseCursor` `SQL_SUCCESS`.
2. **ANSI parity.** ANSI `SQLPrimaryKeys(stmt, null, 0, null, 0,
   customers.as_mut_ptr(), -3)` -> `SQL_SUCCESS`; read the same six-column
   count and the same `(TABLE_NAME, COLUMN_NAME, KEY_SEQ, PK_NAME)` row; close
   the cursor. Assert equality with step 1, then close.
3. **`orders`.** `TableName` = `wide("orders")`, `SQL_NTS`, other filters null
   -> `SQL_SUCCESS`; one row `orders`/`order_id`/1/`PK_orders`;
   `SQLFetch` then `SQL_NO_DATA`; row count `-1`; close.
4. **WCHAR-unit length.** `TableName` = `wide("customers")`, `NameLength3`
   **9**, other filters null -> `SQL_SUCCESS`; exactly one row `customers`.
   A byte reading would have consumed four units (`cust`) and returned zero
   rows. Close.
5. **Literal, not a pattern.** `TableName` = `wide("c%")`, `SQL_NTS` ->
   `SQL_SUCCESS`; zero rows; row count 0. Then `TableName` =
   `wide("customer_")`, `SQL_NTS` -> `SQL_SUCCESS`, zero rows. A search-pattern
   reading would have matched `customers` in both cases. Close between calls.
6. **No match.** `TableName` = `wide("no_such_table_xyz")`, `SQL_NTS` ->
   `SQL_SUCCESS`; `SQLNumResultCols` 6; `SQLFetch` `SQL_NO_DATA`;
   `SQLRowCount` 0. Close.
7. **Empty string vs null.** In turn: `TableName` `wide("")` with
   `NameLength3` 0 -> `SQL_SUCCESS` and zero rows; `TableName` `wide("")` with
   `SQL_NTS` -> zero rows; each call closes its cursor. Then `TableName` null
   with the same `NameLength3` 0 -> `SQL_ERROR`, `diagnostic_state` `HY009`.
   Then all-null catalog/schema with `TableName` `customers` -> one row again
   (null is unconstrained); close so the statement is idle for step 9.
8. **Catalog/schema forwarded.** With `TableName` `customers`: `CatalogName`
   `wide("flex_odbc_test")` `SQL_NTS` -> `SQL_SUCCESS`, zero rows;
   `SchemaName` `wide("dbo")` `SQL_NTS` -> zero rows; `CatalogName` `wide("")`
   `NameLength1` 0 -> zero rows; `SchemaName` `wide("")` `NameLength2` 0 ->
   zero rows. Close between calls. Null catalog/schema returns the one row.
9. **Required `TableName`.** Null table with `NameLength3` 0 ->
   `SQL_ERROR`, `diagnostic_state` `HY009`; null table with `NameLength3`
   `-5` -> `SQL_ERROR`/`HY009` (the null check precedes the length read); a
   non-null catalog `wide("x")` with `-5` and a null table ->
   `SQL_ERROR`/`HY090` (the catalog read precedes the required check). The
   statement stays idle (`SQLNumResultCols` -> `SQL_ERROR`/`HY010`), proving
   nothing was installed. Capture the `request get_primary_keys` line count
   before and after and assert it did not change.
10. **Negative lengths.** For catalog and schema in turn, pass `-5` with a
    non-null `wide("x")` pointer and `TableName` `customers` `SQL_NTS` ->
    `SQL_ERROR`, `diagnostic_state` `HY090`. Then catalog/schema null and
    `TableName` `wide("customers")` with `-5` -> `SQL_ERROR`/`HY090`. The
    statement stays idle, and no `get_primary_keys` frame is added.
11. **Null pointer ignores the length.** Catalog and schema null with both
    `NameLength` set to `-5`, `TableName` `wide("customers")` `SQL_NTS` ->
    `SQL_SUCCESS` and one row; close. A null `TableName` with `-5` is
    `HY009` (step 9), proving the required check, not `HY090`.
12. **Cursor state precedes the filters.** ANSI `SQLExecDirect` a two-column
    select (`select customer_id, name from customers`, `SQL_NTS`) ->
    `SQL_SUCCESS` (cursor open, nothing fetched);
    `SQLPrimaryKeysW` with a null table and `NameLength3` 0 ->
    `SQL_ERROR`, `diagnostic_state` `24000`; repeat with `TableName`
    `wide("customers")` and `NameLength3` `-5` -> `SQL_ERROR`/`24000`;
    `SQLNumResultCols` still 2 (the cursor is untouched).
    `SQLCloseCursor` -> `SQL_SUCCESS`.
13. **Prepared state cleared.** ANSI `SQLPrepare` the same select
    (`SQL_NTS`) -> `SQL_SUCCESS`; `SQLPrimaryKeysW` with `TableName`
    `customers` -> `SQL_SUCCESS`; `SQLCloseCursor` -> `SQL_SUCCESS`;
    `SQLExecute` -> `SQL_ERROR`, `diagnostic_state` `HY010`.
14. **Frames.** With `MOCK_SIDECAR_REPORT` set, count lines equal to
    `"request get_primary_keys"` before and after a successful wide call
    (+1), after a `-5` table length call (+0), and after a null-table call
    (+0). The mock does not echo the filter arguments; steps 4-8 are what
    prove the decoded filters reached the backend.
15. **Sidecar rejection.** Set `MOCK_SIDECAR_MODE=primary-keys-fail` and
    `MOCK_SIDECAR_SQLSTATE=HYT00` **before** allocating a second ENV (the mock
    reads its mode at process start), connect a second DBC, allocate a second
    STMT, and call `SQLPrimaryKeysW` with `TableName` `customers` ->
    `SQL_ERROR`, `diagnostic_state` `HYT00`. Free the second STMT/DBC/ENV and
    remove the two variables.
16. **Transport failure.** Set `MOCK_SIDECAR_MODE=die-after-connect`, allocate
    a third ENV, connect, allocate a STMT, and call -> `SQL_ERROR`,
    `diagnostic_state` `08S01`. Free the handles and remove the variable.
17. **Function id.** ANSI `SQLGetFunctions(dbc, 65, &mut supported)` ->
    `SQL_SUCCESS`, `supported == SQL_TRUE`; the id is shared by both symbols
    and the bitmap is unchanged.
18. **Invalid handles.** `SQLPrimaryKeysW(null, ...)` ->
    `SQL_INVALID_HANDLE`; `SQLPrimaryKeysW(dbc, ...)` (a DBC token passed as a
    statement handle) -> `SQL_INVALID_HANDLE`; allocate a second STMT,
    `SQLFreeHandle(STMT, ...)` -> `SQL_SUCCESS`, then call ->
    `SQL_INVALID_HANDLE`; finally `SQLDisconnect` the DBC and call on the
    still-live first STMT -> `SQL_INVALID_HANDLE`. No diagnostic is posted;
    these handles are invalid, so `SQLGetDiagRec` cannot be used to read one.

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

- `sdk/abi-tests/tests/catalog.rs::primary_keys_through_the_dll` (line 1920:
  the six-column catalog, the `customers`/`orders` key rows, the literal `c%`
  probe, no match, the required-`TableName` `HY009`, the negative-length
  `HY090`, the open-cursor `24000` gate, prepared-state clearing, the
  `primary-keys-fail` mapping, and the invalid handles through the DLL).
- Captured replay scenarios (unchanged): `sql_primary_keys_table`,
  `sql_primary_keys_table_orders`, `sql_primary_keys_table_wildcard`,
  `sql_primary_keys_schema`, `sql_primary_keys_schema_no_match`,
  `sql_primary_keys_catalog`, `sql_primary_keys_catalog_no_match`,
  `sql_primary_keys_no_match`, `sql_primary_keys_open_cursor`,
  `sql_primary_keys_after_prepare`, `sql_primary_keys_then_metadata`,
  `sql_primary_keys_then_fetch`, plus the `dm` scenarios
  `sql_primary_keys_all`, `sql_primary_keys_null_vs_empty`,
  `sql_primary_keys_negative_length`, and `sql_primary_keys_null_handle`.

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, `SUPPORTED_CALLS`,
  and `KNOWN_CALLS` are unchanged; the replay runner keeps driving ANSI
  `SQLPrimaryKeys` only (its `primary_keys` mapping at
  `function_baseline_replay.rs`, line 755, stays as it is).
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). The
  `replayable_scenarios_are_the_expected_set` list is unchanged.
- Every existing `sql_primary_keys_*` scenario keeps its outcome: the twelve
  flex/portable ones (`table`, `table_orders`, `table_wildcard`, `schema`,
  `schema_no_match`, `catalog`, `catalog_no_match`, `no_match`,
  `open_cursor`, `after_prepare`, `then_metadata`, `then_fetch`) replay green;
  the four `dm` ones (`all`, `null_vs_empty`, `negative_length`, `null_handle`)
  are never replayed. `SQLPrimaryKeysW` does not touch the capture or the ANSI
  result.
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `set_env_attr_invalid_attribute`, `connect_empty_connection_string`, and
  `diag_rec_iteration` are unchanged.
- The Power BI Import fixture's `SQLPrimaryKeysW` probe is recorded in that
  fixture's `knownMissingFunctions`, not as a data-session replay step
  (`docs/archive/deferred.md`, 2026-12-02), so it does not enter the flex/portable set
  with this change.
- Assertions: direct `assert_eq!` in the ABI test for the return code, the
  `SQLNumResultCols`/`SQLDescribeCol`/`SQLFetch`/`SQLGetData`/`SQLRowCount`
  result shape, the `SQLGetFunctions` answer, and untouched state;
  `diagnostic_state` for `HY009`, `HY090`, `24000`, `HYT00`, and `08S01`. No
  `step_matches` changes.

## Shared-file updates (coder)

Numbers recomputed from the tree on this branch; do not copy them from the
brief.

- `sdk/abi-tests/exported-symbols.txt`: add `"SQLPrimaryKeysW"` beside
  `"SQLPrimaryKeys"`. `sdk/abi-tests/tests/export_table.rs` compares the actual
  DLL export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` then covers the
  symbol. Add `PrimaryKeysWFn` (beside
  `PrimaryKeysFn`, line 255) and `primary_keys_w_through_the_dll`.
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/developer/conformance-matrix.md`: title "the 55 exports" -> "the 56 exports"
  (line 1); add a `SQLPrimaryKeysW` row after `SQLPrimaryKeys` (line 64) with
  UTF-16LE filters, `SQLWCHAR`-counted `NameLength1..3`, all three names as
  literal values (never patterns), a null `TableName` as `HY009` and a null
  catalog/schema as the unconstrained filter (`""` denotes the empty
  catalog/schema), a negative length other than `SQL_NTS` as `HY090`, the
  open-cursor `24000` gate before the filter reads and the required check, the
  identical six-column result set, and the inherited `HYT00`/`HY000`/`08S01`
  mapping; reference-derived, ABI `primary_keys_w_through_the_dll`. Extend the
  no-capture note (lines 105-119) from sixteen to seventeen wide entrypoints
  and name `SQLPrimaryKeysW`; state that its lengths are `SQLWCHAR` units like
  `SQLTablesW`/`SQLColumnsW`.
- `docs/handoff.md`: "55 exports" -> 56 (line 29); add `SQLPrimaryKeysW` to the
  surface list (line 33) and to both wide lists (lines 38 and 40-44); change
  "sixteen Phase 5 wide entrypoints" to seventeen (line 40); remove
  `SQLPrimaryKeysW` from the remaining W-list (lines 47 and 61). The replay
  counts (225 passed, 3 pending, 0 failed) are unchanged.
- `DEVELOPMENT.md`: "the 55 exports" -> 56 (line 202); the ABI test row `34`
  -> `35` (line 171).
- `docs/archive/roadmap.md`: Phase 5 ledger line (line 728) — add `SQLPrimaryKeysW` to
  the landed wide list and remove it from the remaining W-list; keep the
  remaining wide entrypoints listed.
- `sdk/src/odbc/ffi/mod.rs`: add `SQLPrimaryKeysW` to the `statement` re-export
  list (lines 35-41).
- `sdk/src/odbc/functions.rs`: **no change.** `SQL_API_SQLPRIMARYKEYS` (65)
  covers both symbols and is already `true`.
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 41)`. Update the comment (lines 140-143) to "56
  exported symbols over 39 supported ids (the seventeen W symbols share ids 6,
  7, 8, 11, 19, 40, 41, 45, 47, 54, 65, 1007, 1010, 1011, 1014, 1016, and
  1020)".
- `sdk/src/odbc/ffi/statement.rs`: add `SQLPrimaryKeysW` beside the ANSI
  entrypoint under `guard_with_handle` + the same handle/connection/cursor/
  filter order. Prefer factoring the shared flow out of `primary_keys` the way
  `tables(...)`/`columns(...)` serve both forms, with a `wide` flag selecting
  `read_wide_filter`; keep the `TableName` null check before its length read.
  Reuse `PrimaryKeyFilters`, the existing `get_primary_keys` request,
  `begin_catalog_call`, and `install_catalog_result`. No protocol change.
- The mock and the CSV samples: **no change.** They already answer
  `get_primary_keys` and expose the two sample key rows; the width is a
  host-boundary concern only.
- `.claude/rules/odbc-behavior.md` (outside this spec's edit scope): the
  `SQLPrimaryKeys` bullet ends "`SQLPrimaryKeysW` is Phase 5" and the file says
  sixteen wide entrypoints (two places). Update the bullet with
  `SQLPrimaryKeysW` (UTF-16LE filters, `SQLWCHAR`-counted `NameLength1..3`,
  literal names, null `TableName` `HY009`, null catalog/schema unconstrained,
  negative other than `SQL_NTS` `HY090`, open-cursor gate first, the six-column
  result set) and the count/list; route it through the architect if the coder
  does not own that file.

## Conflicts / pending

- **No SQL Server capture exists** for `SQLPrimaryKeysW`; the ANSI
  `sql_primary_keys_*` captures and the direct-FFI ABI test are the only
  oracle. The capture-based replay set is unchanged.
- **The function page is silent on the null-pointer rule for
  `CatalogName`/`SchemaName`.** The Arguments section states only the
  empty-string semantics and the metadata-id behavior; the reference-only
  `sql_primary_keys_*` captures and the landed ANSI host (`read_filter`) define
  a null catalog/schema as the unconstrained filter. The wide form mirrors
  ANSI; this is a documented reference gap, not a capture conflict.
- **`HY009` is host-produced for a null `TableName`.** The reference marks the
  row (DM) and the phase-4 capture shows the Driver Manager producing it
  (`flex/dm`); the direct-FFI wide test calls the DLL, so the host produces the
  same `SQL_ERROR`/`HY009` (the same producer difference already documented
  for `HY090`). The `SQL_ATTR_METADATA_ID == SQL_TRUE` null catalog/schema
  `HY009` paths are reference-derived phase-5 scenarios (the attribute is
  implemented; this wide fixture leaves it at the `SQL_FALSE` default).
- **Catalog/schema matching is backend-owned, and the mock models the sample's
  catalog/schema as NULL.** Any non-null `CatalogName`/`SchemaName` filter
  (literal or `""`) yields zero rows; the reference's "`""` denotes tables
  without a catalog/schema" is not positively staged, matching the
  `SQLTablesW`/`SQLColumnsW` precedent.
- **The mock cannot echo catalog filter arguments.** `MOCK_SIDECAR_REPORT`
  logs only `request get_primary_keys`, so no ABI step asserts the forwarded
  string bytes. The literal, empty/null, catalog/schema, and unit-count steps
  prove the decoded filters reached the backend through their result sets.
- **Non-ASCII filters cannot be positively staged.** The sample key tables and
  columns are ASCII, so a non-ASCII filter yields an empty result and cannot
  prove exact code-point round-tripping. The ABI test asserts ASCII text and
  unit counts; the UTF-16 decode itself is covered by
  `strings.rs::wide_non_ascii_round_trips`.
- **A malformed but successful catalog reply is still `HY000`-deferred**
  (`docs/archive/deferred.md`, 2026-12-03, open). There is no mock mode for it; the
  wide form inherits the ANSI gap and is not tested for it here.
- **The `HY090` "maximum length exceeded" row is unreachable** through
  `SQLSMALLINT` lengths (resolved decision 2) and is not tested.
