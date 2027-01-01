# SQLTablesW (Phase 5)

## Reference

- [SQLTables function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqltables-function?view=sql-server-ver17)
  (fetched 2026-12-04; source of the digest: the Syntax block, the four
  `NameLength` argument rules, the Returns line, the complete SQLSTATE table,
  and the Comments sections on search patterns, `TableType` value lists, and
  the result-set columns)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  (fetched 2026-12-04; states count-of-characters vs count-of-bytes and lists
  `SQLTables` among the functions with ANSI and W versions)
- Windows SDK `um/sql.h` (10.0.26100.0) for `SQLWCHAR`, `SQLSMALLINT`,
  `SQLRETURN`, and `SQL_NTS`; `um/sqlext.h` for the catalog SQLSTATEs.

This is a **reference-derived spec**. There is no SQL Server capture for the
wide entrypoint, no `tables_*_w` (or any `SQLTablesW`) baseline scenario exists,
and CI has no SQL Server, so no `ScenarioDefinition` is added and
`test-data/expected/function-baselines.json` is unchanged. The precedents are
`docs/test-specs/phase-4/sql-tables.md` (the ANSI host behavior this form
mirrors), `docs/test-specs/phase-5/sql-describe-col-w.md` (the
`SQLWCHAR`-counted argument rule), and `docs/test-specs/phase-5/sql-get-info-w.md`
(the reference-derived spec shape). The test of record is the direct-FFI ABI
test `tables_w_through_the_dll`; the capture-based replay set is unchanged.

The target is `SQLTablesW` only. The ANSI `SQLTables` is landed
(`sdk/src/odbc/ffi/statement.rs`, line 1870) and is the behavioral template:
it forwards the four filters verbatim in a `get_tables` request and installs the
reply's five-column `Result` and first `Page`. The wide form changes only the
boundary: the four name pointers are `SQLWCHAR *` (UTF-16LE) and
`NameLength1..4` count `SQLWCHAR` (16-bit) units. No protocol frame is added and
the sidecar is unaware of the width.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLTables(  
     SQLHSTMT       StatementHandle,  
     SQLCHAR *      CatalogName,  
     SQLSMALLINT    NameLength1,  
     SQLCHAR *      SchemaName,  
     SQLSMALLINT    NameLength2,  
     SQLCHAR *      TableName,  
     SQLSMALLINT    NameLength3,  
     SQLCHAR *      TableType,  
     SQLSMALLINT    NameLength4);  
```

The wide form `SQLTablesW` substitutes `SQLWCHAR *` for each of the four name
pointers; the four `NameLength` arguments stay `SQLSMALLINT` and count
`SQLWCHAR` units (see "Unicode argument units").

### Arguments

*StatementHandle* [Input] Statement handle for retrieved results.

*CatalogName* [Input] Catalog name. The *CatalogName* argument accepts search
patterns if the SQL\_ODBC\_VERSION environment attribute is SQL\_OV\_ODBC3; it
does not accept search patterns if SQL\_OV\_ODBC2 is set. If a driver supports
catalogs for some tables but not for others, such as when a driver retrieves
data from different DBMSs, an empty string ("") indicates those tables that do
not have catalogs.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*CatalogName* is treated as an identifier and its case is not significant. If
it is SQL\_FALSE, *CatalogName* is a pattern value argument; it is treated
literally, and its case is significant. For more information, see [Arguments in
Catalog Functions](../develop-app/arguments-in-catalog-functions).

*NameLength1* [Input] Length in characters of \**CatalogName*.

*SchemaName* [Input] String search pattern for schema names. If a driver
supports schemas for some tables but not for others, such as when a driver
retrieves data from different DBMSs, an empty string ("") indicates those
tables that do not have schemas.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*SchemaName* is treated as an identifier and its case is not significant. If it
is SQL\_FALSE, *SchemaName* is a pattern value argument; it is treated
literally, and its case is significant.

*NameLength2* [Input] Length in characters of \**SchemaName*.

*TableName* [Input] String search pattern for table names.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*TableName* is treated as an identifier and its case is not significant. If it
is SQL\_FALSE, *TableName* is a pattern value argument; it is treated
literally, and its case is significant.

*NameLength3* [Input] Length in characters of \**TableName*.

*TableType* [Input] List of table types to match.

Notice that the SQL\_ATTR\_METADATA\_ID statement attribute has no effect upon
the *TableType* argument. *TableType* is a value list argument, regardless of
the setting of SQL\_ATTR\_METADATA\_ID.

*NameLength4* [Input] Length in characters of \**TableType*.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING, SQL\_ERROR, or
SQL\_INVALID\_HANDLE.

### SQLSTATE

When **SQLTables** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an associated
SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values typically returned by **SQLTables**
and explains each one in the context of this function; the notation "(DM)"
precedes the descriptions of SQLSTATEs returned by the Driver Manager. The
return code associated with each SQLSTATE value is SQL\_ERROR, unless noted
otherwise.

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

### Argument rules (from Comments)

- **`CatalogName` empty string.** "If a driver supports catalogs for some
  tables but not for others, such as when a driver retrieves data from
  different DBMSs, an empty string ("") indicates those tables that do not have
  catalogs." `SchemaName` has the same sentence for schemas.
- **Search patterns.** "The *SchemaName* and *TableName* arguments accept
  search patterns. The *CatalogName* argument accepts search patterns if the
  SQL\_ODBC\_VERSION environment attribute is SQL\_OV\_ODBC3; it does not
  accept search patterns if SQL\_OV\_ODBC2 is set."
- **`TableType` is a value list, not a pattern.** "If *TableType* is not an
  empty string, it must contain a list of comma-separated values for the types
  of interest; each value can be enclosed in single quotation marks (') or
  unquoted, for example, 'TABLE', 'VIEW' or TABLE, VIEW." and "If the data
  source does not support a specified table type, **SQLTables** does not return
  any results for that type."
- **`TableType` empty string.** "An application should always specify the
  table type in uppercase"; the value list rule above leaves an empty
  `TableType` as no type restriction (the ANSI capture
  `sql_tables_table_type` records the empty-list result).
- **Enumeration forms.** "If *CatalogName* is SQL\_ALL\_CATALOGS and
  *SchemaName* and *TableName* are empty strings, the result set contains a
  list of valid catalogs for the data source. (All columns except the
  TABLE\_CAT column contain NULLs.)" The analogous SQL\_ALL\_SCHEMAS and
  SQL\_ALL\_TABLE\_TYPES sentences follow.
- **Result set.** "**SQLTables** returns the results as a standard result set,
  ordered by TABLE\_TYPE, TABLE\_CAT, TABLE\_SCHEM, and TABLE\_NAME." The
  columns are TABLE\_CAT, TABLE\_SCHEM, TABLE\_NAME, TABLE\_TYPE, REMARKS
  (columns 1–5, all Varchar; "Additional columns beyond column 5 (REMARKS) can
  be defined by the driver").
- **Result columns beyond column 5.** "Additional columns beyond column 5
  (REMARKS) can be defined by the driver. An application should gain access to
  driver-specific columns by counting down from the end of the result set
  instead of specifying an explicit ordinal position."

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

`SQLTables` is in that page's list of functions that support both Unicode (W)
and ANSI (A) versions: "**... SQLTablePrivileges** **SQLTables**".

## Resolved decisions

### 1. `NameLength1..4` count `SQLWCHAR` units (16-bit words), not bytes

The function page defines each as "Length in **characters** of
\**CatalogName*" (and the three siblings). The Unicode page says that for
"Unicode functions that always return or take strings or length arguments, the
arguments are passed as count-of-characters", and that "Count-of-characters
refers to ... the number of WCHAR (16-bit words) for UNICODE functions."

`SQLTablesW` takes only string/length arguments (there is no server length
information and no opaque transfer-size argument), so it is not the
`SQLGetInfoW` count-of-bytes exception. Therefore:

- Each `NameLengthN` is the `SQLWCHAR` count of the corresponding buffer,
  including or excluding the NUL as the application chooses (a positive length
  selects that many units; `SQL_NTS` scans to the NUL).
- A non-BMP character is a surrogate pair and counts as two units.
- The ANSI form counts bytes in the active code page (its `SQLCHAR` length).

Consequence for the ABI test: a `TableName` buffer containing `c%` with
`NameLength3 == 2` selects the pattern `c%` (one row, `customers`). Had the
length been interpreted as bytes, only the first unit `c` would have been read
(a literal `c`, no rows). That step pins the decision.

### 2. `SQL_NTS` and negative lengths

- `SQL_NTS` (-3) scans to the first NUL unit, bounded by the host's
  `MAX_STRING_UNITS` (524,288 units).
- Any other negative length is `SQL_ERROR`/`HY090` ("(DM) The value of one of
  the length arguments was less than 0 but not equal to SQL\_NTS"), for a
  non-null name pointer. This mirrors the ANSI host's `read_filter` ->
  `read_string` path exactly.
- A positive length, including 0, selects exactly that many units without
  scanning.
- `NameLength` is `SQLSMALLINT`, so its largest positive value (32,767) is below
  the host's 524,288-unit cap; the reference's "exceeded the maximum length"
  `HY090` row is **unreachable** through this ABI and is not tested. The ANSI
  form has the same property against `MAX_STRING_BYTES`.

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

Therefore the wide form must add a `read_wide_filter` that mirrors this order
(`read_wide_string` alone returns `String::new()` for a null pointer and would
conflate null with empty):

- null pointer -> `None` (unconstrained), length ignored;
- non-null pointer -> `Some(read_wide_string(pointer, i32::from(length)))`,
  with `DriverError::InvalidLength` -> `HY090`.

Semantics, matching ANSI and the `sql_tables_null_vs_empty` capture:

- All four null -> the whole sample catalog (`customers`, `orders`).
- `TableName` empty (`""`, length 0 or `SQL_NTS`) -> only the empty table name,
  so zero rows for the sample.
- `CatalogName`/`SchemaName` empty -> only the tables without a catalog/schema;
  the sample's catalog and schema cells are NULL, so zero rows.
- `TableType` empty -> no type restriction -> both rows (the value-list rule,
  not the empty-name rule).
- A null pointer with a negative `NameLength` succeeds (unconstrained); a
  non-null pointer with the same negative length is `HY090`.

### 4. Ordered argument reads

The ANSI tuple is evaluated left to right: catalog, schema, table, table type.
All four failures post the same `HY090`, so the relative order among the four is
**not observable**; what is observable is:

- `SQL_INVALID_HANDLE` (null, wrong-type, stale/freed, disconnected) precedes
  everything and carries no diagnostic.
- The open-cursor `24000` check precedes the filter reads, so an open cursor
  with a negative name length is `24000`, not `HY090`.
- The filter reads precede the `get_env` lookup (`08001`) and the request, so a
  bad length sends no `get_tables` frame.
- A null pointer suppresses its own length error per argument (item 3), while
  a bad length on any non-null argument still yields `HY090`.

### 5. `HY009` under `SQL_ATTR_METADATA_ID = SQL_TRUE`

`SQL_ATTR_METADATA_ID` is implemented at statement and connection scope (phase
5; `docs/test-specs/phase-5/sql-attributes.md`). Under effective `SQL_FALSE`
(the capture's state) null name pointers are the unconstrained filter and never
`HY009`. Under effective `SQL_TRUE` (resolved by the sidecar: statement
setting, else connection setting, else `SQL_FALSE`) a null
`CatalogName`/`SchemaName`/`TableName` is `HY009` (`CatalogName` included
because `SQL_CATALOG_NAME` returns `"Y"`), the names are identifiers with
case-insensitive folding, literal `%`/`_`, and `"`-delimited literals, and
`TableType` remains a value list (phase-5 scenario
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
`08003` is not produced by `SQLTables` in any reachable state (a statement
cannot be allocated without an open connection). The wide form inherits this.

### 8. Result-set handling and truncation are unchanged

`SQLTablesW` writes no application buffer. A successful call installs the
sidecar reply's five-column `Result` and first `Page` through the same
`install_catalog_result` path as ANSI, so `SQLNumResultCols`, `SQLFetch`,
`SQLGetData`, `SQLBindCol`, `SQLDescribeCol`, `SQLColAttribute`, and
`SQLRowCount` read it exactly as they do after ANSI `SQLTables`. Truncation is a
`SQLGetData`/`SQLBindCol` concern, not a `SQLTablesW` concern; no `01004` is
posted by this function.

### 9. Sidecar mapping is inherited unchanged

- A sidecar rejection is mapped from the operation reply's `sql_state` (empty ->
  `HY000`).
- An unexpected response (not an `Operation`) is `HY000`.
- A transport failure is `08S01` and shuts the sidecar down.
- A successful reply installs the catalog result; a failure leaves the statement
  idle (`begin_catalog_call` already cleared the query, prepared state, result,
  and IRD before the request).
- `get_env` failing (environment token missing) is `08001`; this is a defensive
  path and is not staged.

### 10. `SQLGetFunctions` id

`SQL_API_SQLTABLES` is **54** (`sdk/src/odbc/functions.rs`, line 117) and is
already `true`. The wide symbol shares id 54 with the ANSI symbol, exactly as
the other nine wide symbols share their ANSI ids. The supported bitmap and the
individual answers do not change; only the export count and the wide-id comment
in `test-harness/tests/connection_get_functions.rs` need updating.

## Host behavior contract

`SQLTablesW` mirrors ANSI `SQLTables`; only the four name pointers and their
lengths change. Validation and call order, checked in this order:

1. **Handle.** `guard_with_handle(SQL_HANDLE_STMT, ...)`; null, wrong-type,
   bogus, or stale/freed token -> `SQL_INVALID_HANDLE`, no diagnostic.
2. **Connection.** Resolve the statement's DBC; a disconnected connection ->
   `SQL_INVALID_HANDLE` (the state `SQLDisconnect` leaves behind, D1). Not
   `08003`.
3. **Clear diagnostics** (`stmt.diags.clear()`).
4. **Open cursor.** A result currently installed on the statement ->
   `SQL_ERROR`/`24000`, before reading any filter or changing state.
5. **Read the four filters**, left to right (catalog, schema, table, type),
   each with `read_wide_filter`: null -> `None`; otherwise `SQL_NTS` scans,
   a negative other than `SQL_NTS` -> `SQL_ERROR`/`HY090` (nothing written,
   no request), a positive length selects that many units.
6. **Environment.** Missing environment -> `SQL_ERROR`/`08001` (defensive).
7. **Begin the catalog call**: clear the prepared query, prior result, row
   count, and IRD (`stmt.begin_catalog_call()`).
8. **Request.** Send `GetTablesRequest { connection_id, statement_id, catalog,
   schema, table, table_type, max_rows: PAGE_SIZE }` through the existing
   `get_tables` frame; on success install `Result`/first `Page`
   (`install_catalog_result`); map a failure as in resolved decision 9.

The wide form forwards the decoded UTF-16 filters to the same UTF-8 protobuf
fields the ANSI form fills, so the backend's pattern/value-list semantics and
the mock's `filtered_tables` are unchanged.

ANSI parity: for ASCII filters the decoded strings and the installed result
sets are identical. The wide form differs only for non-ASCII filter text, which
the ANSI form receives in the active code page and the wide form receives as
UTF-16.

### SQLSTATEs this slice can produce

- **Produced by `SQLTablesW`:** `HY090` (a non-null name pointer with a
  negative length other than `SQL_NTS`), `24000` (open cursor), and the
  inherited sidecar states `HY000`, `08S01` (plus a backend-supplied state such
  as `HYT00` in the `tables-fail` mock mode).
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
captured through ANSI `SQLTables` (`sql_tables_*`), and no SQL Server capture
exists for the wide entrypoint. Each row is a host/ABI test scenario, classified
for replay. All rows are exercised in
`sdk/abi-tests/tests/catalog.rs::tables_w_through_the_dll`.

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `tables_w_all_filters_null` | Four null pointers return the sample catalog's five columns and two rows, row count `-1`, and clear diagnostics. | none / portable | ABI 1 |
| `tables_w_matches_ansi` | The wide all-null call installs the same columns and TABLE_NAME values as ANSI `SQLTables`. | none / portable | ABI 2 |
| `tables_w_wildcard_nts` | `TableName` `c%` with `SQL_NTS` selects only `customers`. | none / portable | ABI 3 |
| `tables_w_length_counts_wchar_units` | `TableName` `c%` with `NameLength3` 2 selects `customers`, pinning WCHAR-unit counting. | none / portable | ABI 4 |
| `tables_w_exact_filter` | `TableName` `customers` with `SQL_NTS` selects the one row. | none / portable | ABI 5 |
| `tables_w_no_match` | An unknown name is a successful five-column, zero-row result with row count 0. | none / portable | ABI 6 |
| `tables_w_empty_string_vs_null` | Null is unconstrained; `""` for table, catalog, or schema matches only the empty name (zero rows). | none / portable | ABI 7 |
| `tables_w_table_type_value_list` | `TABLE` selects both rows, `'VIEW'` selects none, and `""` applies no restriction. | none / portable | ABI 8 |
| `tables_w_negative_name_length` | Each non-null name pointer with `-5` is `HY090`, installs nothing, and sends no request. | none / portable | ABI 9 |
| `tables_w_null_pointer_ignores_length` | A null pointer with a negative length succeeds and is unconstrained; per-argument null suppresses only its own length error. | none / portable | ABI 10 |
| `tables_w_cursor_state_precedes_length` | An open cursor is `24000` even with a negative length, and the cursor is untouched. | none / portable | ABI 11 |
| `tables_w_clears_prepared_state` | A successful wide catalog call clears the prepared query, so the next `SQLExecute` is `HY010`. | none / portable | ABI 12 |
| `tables_w_forwards_get_tables` | A successful call sends one `request get_tables` frame; a `HY090` call sends none. | none / portable | ABI 13 |
| `tables_w_sidecar_rejection` | A `tables-fail` rejection is mapped to its SQLSTATE (`HYT00`). | none / portable | ABI 14 |
| `tables_w_transport_failure` | A dead sidecar is `08S01`. | none / portable | ABI 15 |
| `tables_w_get_functions_id` | `SQLGetFunctions` reports id 54 supported for the ANSI/wide pair. | none / portable | ABI 16 |
| `tables_w_invalid_handles` | Null, wrong-type, freed, and post-disconnect statements are `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates invalid handles before the driver) | ABI 17 |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change.

## Expected outcomes

The setup connects with `DSN=mock`; the mock's sample catalog is
`["customers", "orders"]`, both `TABLE`, with NULL catalog, schema, and remarks.
The five columns are TABLE_CAT, TABLE_SCHEM, TABLE_NAME, TABLE_TYPE, REMARKS.
"Rows" are TABLE_NAME values read with ANSI `SQLGetData` (column 3,
`SQL_C_CHAR`).

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLTablesW` | all four null, lengths 0 | `SQL_SUCCESS` | — | 5 columns; rows `customers`,`orders`; row count `-1`; no diagnostic |
| `SQLTables` (ANSI) | all four null | `SQL_SUCCESS` | — | identical 5 columns and rows |
| `SQLTablesW` | `TableName` `c%`, `SQL_NTS` | `SQL_SUCCESS` | — | row `customers` |
| `SQLTablesW` | `TableName` `c%`, `NameLength3` 2 | `SQL_SUCCESS` | — | row `customers` (WCHAR units) |
| `SQLTablesW` | `TableName` `customers`, `SQL_NTS` | `SQL_SUCCESS` | — | row `customers` |
| `SQLTablesW` | `TableName` `no_such_table_xyz`, `SQL_NTS` | `SQL_SUCCESS` | — | 5 columns; no rows; row count 0 |
| `SQLTablesW` | `TableName` `""`, length 0 or `SQL_NTS` | `SQL_SUCCESS` | — | no rows |
| `SQLTablesW` | `CatalogName` `""` or `SchemaName` `""` | `SQL_SUCCESS` | — | no rows |
| `SQLTablesW` | `TableType` `TABLE` | `SQL_SUCCESS` | — | rows `customers`,`orders` |
| `SQLTablesW` | `TableType` `'VIEW'` | `SQL_SUCCESS` | — | no rows |
| `SQLTablesW` | `TableType` `""`, length 0 | `SQL_SUCCESS` | — | rows `customers`,`orders` |
| `SQLTablesW` | each `NameLengthN` `-5` with a non-null pointer | `SQL_ERROR` | `HY090` | nothing installed; no `get_tables` frame |
| `SQLTablesW` | all pointers null, each length `-5` | `SQL_SUCCESS` | — | rows `customers`,`orders` |
| `SQLTablesW` | open cursor, `NameLength3` `-5` | `SQL_ERROR` | `24000` | open cursor untouched |
| `SQLTablesW` | open cursor, valid filters | `SQL_ERROR` | `24000` | open cursor untouched |
| `SQLTablesW` | after `SQLPrepare`, all filters null | `SQL_SUCCESS` | — | catalog installed; prepared state cleared |
| `SQLExecute` | after the catalog call and `SQLCloseCursor` | `SQL_ERROR` | `HY010` | nothing executed |
| `SQLTablesW` | `tables-fail`, state `HYT00` | `SQL_ERROR` | `HYT00` | mapped from the operation reply |
| `SQLTablesW` | `die-after-connect` | `SQL_ERROR` | `08S01` | sidecar shut down |
| `SQLGetFunctions` | id 54 | `SQL_SUCCESS` | — | `SQL_TRUE` |
| `SQLTablesW` | null / DBC-as-STMT / freed STMT / post-disconnect | `SQL_INVALID_HANDLE` | — | no diagnostic |

## Test plan

### `sdk/abi-tests/tests/catalog.rs::tables_w_through_the_dll`

Mirror `tables_through_the_dll` (line 614): the same `CONFIG_ENV_LOCK`,
temporary `driver.properties`, `mock_sidecar_path()`, `library()`, and cleanup.
Add:

- `type TablesWFn = unsafe extern "system" fn(SqlHandle, *mut u16, i16, *mut
  u16, i16, *mut u16, i16, *mut u16, i16) -> SqlReturn;` and resolve
  `b"SQLTablesW\0"`.
- Reuse `wide(text) -> Vec<u16>` (line 974) and `diagnostic_state` (line 986)
  with the existing ANSI `GetDiagRecFn`.
- Resolve the existing `AllocHandleFn`, `FreeHandleFn`, `SetEnvAttrFn`,
  `DriverConnectFn`, `DisconnectFn`, `TablesFn` (ANSI), `NumResultColsFn`,
  `FetchFn`, `GetDataFn`, `CloseCursorFn`, `RowCountFn`, `ExecDirectFn`,
  `PrepareFn`, `ExecuteFn`, and `GetFunctionsFn`.
- Set `MOCK_SIDECAR_REPORT` to a file in the temp dir for the frame-count step,
  as `get_info_w_through_the_dll` does; the mock logs only `request get_tables`
  (it never echoes the filter values).

Setup: allocate the ENV, set `SQL_ATTR_ODBC_VERSION` to 3, allocate the DBC,
`SQLDriverConnect` with `DSN=mock;` (`SQL_NTS` -3, 128-byte output), allocate
one STMT, and use `wide(...)` buffers for the filters.

1. **All filters null.** `SQLTablesW(stmt, null, 0, null, 0, null, 0, null,
   0)` -> `SQL_SUCCESS`; `SQLNumResultCols` 5; `SQLFetch` `SQL_SUCCESS` and
   `SQLGetData(3, SQL_C_CHAR, 32)` reports indicator 9 and `customers\0`;
   second fetch reports `orders\0`; third fetch `SQL_NO_DATA`; `SQLRowCount`
   `-1`; ANSI `SQLGetDiagRec(stmt, 1, ...)` is `SQL_NO_DATA` (diagnostics
   cleared); `SQLCloseCursor` `SQL_SUCCESS`.
2. **ANSI parity.** ANSI `SQLTables(stmt, null, 0, null, 0, null, 0, null, 0)`
   -> `SQL_SUCCESS`; read the same two TABLE_NAME values and the same
   5-column count; close the cursor. Assert equality with step 1, then close.
3. **Wildcard `SQL_NTS`.** `TableName` = `wide("c%")`, `NameLength3` -3, other
   filters null -> `SQL_SUCCESS`; exactly one row, `customers`; `SQLFetch` then
   `SQL_NO_DATA`; row count `-1`; close.
4. **WCHAR-unit length.** `TableName` = `wide("c%")`, `NameLength3` **2**, other
   filters null -> `SQL_SUCCESS`; exactly one row, `customers`. A byte reading
   would have consumed only the first unit (`c`) and returned zero rows. Close.
5. **Exact filter.** `TableName` = `wide("customers")`, `SQL_NTS` ->
   `SQL_SUCCESS`; one row, `customers`. Close.
6. **No match.** `TableName` = `wide("no_such_table_xyz")`, `SQL_NTS` ->
   `SQL_SUCCESS`; `SQLNumResultCols` 5; `SQLFetch` `SQL_NO_DATA`;
   `SQLRowCount` 0. Close.
7. **Empty string vs null.** In turn, with the other filters null:
   `TableName` `wide("")` with `NameLength3` 0 -> `SQL_SUCCESS` and zero rows;
   `TableName` `wide("")` with `SQL_NTS` -> zero rows;
   `CatalogName` `wide("")` with `NameLength1` 0 -> zero rows;
   `SchemaName` `wide("")` with `NameLength2` 0 -> zero rows. Each call closes
   its cursor. Then all-null -> two rows again (null is unconstrained).
8. **`TableType` value list.** `TableType` `wide("TABLE")` `SQL_NTS` -> two
   rows; `wide("'VIEW'")` `SQL_NTS` -> zero rows; `wide("")` with `NameLength4`
   0 -> two rows (empty list applies no restriction). Close between calls.
9. **Negative lengths.** For each of the four arguments in turn, pass `-5`
   with a non-null `wide("x")` pointer and the others null -> `SQL_ERROR`,
   `diagnostic_state` `HY090`; the statement stays idle (`SQLNumResultCols` ->
   `SQL_ERROR`/`HY010`), proving nothing was installed. Capture the
   `request get_tables` line count before and after and assert it did not
   change.
10. **Null pointer ignores the length.** All four pointers null with every
    `NameLength` set to `-5` -> `SQL_SUCCESS` and two rows. Then a mixed case:
    catalog/schema/type null with `-5`, `TableName` non-null `wide("x")` with
    `-5` -> `SQL_ERROR`/`HY090` (only the non-null argument's length is
    checked). Close.
11. **Cursor state precedes the length.** ANSI `SQLExecDirect` the two-column
    select (`SQL_NTS`) -> `SQL_SUCCESS` (cursor open, nothing fetched);
    `SQLTablesW` with `NameLength3` `-5` and a non-null pointer ->
    `SQL_ERROR`, `diagnostic_state` `24000`; `SQLNumResultCols` still 2 (the
    cursor is untouched). Repeat with all-null filters -> `SQL_ERROR`/`24000`.
    `SQLCloseCursor` -> `SQL_SUCCESS`.
12. **Prepared state cleared.** ANSI `SQLPrepare` the credit-limit select
    (`SQL_NTS`) -> `SQL_SUCCESS`; `SQLTablesW` all null -> `SQL_SUCCESS`;
    `SQLCloseCursor` -> `SQL_SUCCESS`; `SQLExecute` -> `SQL_ERROR`,
    `diagnostic_state` `HY010`.
13. **Frames.** With `MOCK_SIDECAR_REPORT` set, count lines equal to
    `"request get_tables"` before and after a successful all-null wide call
    (+1) and after a `-5` table length call (+0). The mock does not echo the
    filter arguments; steps 3–8 are what prove the decoded filters reached the
    backend.
14. **Sidecar rejection.** Set `MOCK_SIDECAR_MODE=tables-fail` and
    `MOCK_SIDECAR_SQLSTATE=HYT00` **before** allocating a second ENV (the mock
    reads its mode at process start), connect a second DBC, allocate a second
    STMT, and call `SQLTablesW` all null -> `SQL_ERROR`, `diagnostic_state`
    `HYT00`. Free the second STMT/DBC/ENV and remove the two variables.
15. **Transport failure.** Set `MOCK_SIDECAR_MODE=die-after-connect`, allocate
    a third ENV, connect, allocate a STMT, and call -> `SQL_ERROR`,
    `diagnostic_state` `08S01`. Free the handles and remove the variable.
16. **Function id.** ANSI `SQLGetFunctions(dbc, 54, &mut supported)` ->
    `SQL_SUCCESS`, `supported == SQL_TRUE`; the id is shared by both symbols
    and the bitmap is unchanged.
17. **Invalid handles.** `SQLTablesW(null, ...)` -> `SQL_INVALID_HANDLE`;
    `SQLTablesW(dbc, ...)` (a DBC token passed as a statement handle) ->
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

None required. No new string helper is expected: the wide filter reader is a
thin wrapper over the existing `strings.rs::read_wide_string`, whose tests
(`wide_nts_reads_up_to_the_nul`, `wide_explicit_length_is_honoured`,
`wide_null_pointer_is_an_empty_string`,
`wide_explicit_lengths_above_i16_max_are_accepted`,
`wide_negative_length_other_than_nts_is_rejected`) already cover the units and
error paths. If implementation needs a new helper, the fixture is frozen: stop
and route it through the architect.

### ANSI tests this spec mirrors

- `test-harness/tests/statement_tables.rs::statement_tables` (all-null catalog,
  exact/wildcard/no-match filters, explicit length, `TableType` value list,
  null vs empty, negative length `HY090`, metadata, open cursor `24000`,
  prepared-state clearing, `tables-fail`, `08S01`, stale and disconnected
  handles).
- `sdk/abi-tests/tests/catalog.rs::tables_through_the_dll` (the five-column
  catalog, the wildcard filter, the open-cursor gate, the empty result, and the
  invalid handles through the DLL).
- Captured replay scenarios (unchanged): `sql_tables_all`, `sql_tables_exact`,
  `sql_tables_wildcard`, `sql_tables_no_match`, `sql_tables_table_type`,
  `sql_tables_null_vs_empty`, `sql_tables_open_cursor`,
  `sql_tables_after_prepare`, `sql_tables_then_metadata`,
  `sql_tables_then_fetch`, plus the `dm` scenario `sql_tables_null_handle`.

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, `SUPPORTED_CALLS`,
  and `KNOWN_CALLS` are unchanged; the replay runner keeps driving ANSI
  `SQLTables` only.
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). The
  `replayable_scenarios_are_the_expected_set` list is unchanged.
- Every existing `sql_tables_*` scenario keeps its outcome: the ten
  flex/portable ones replay green, `sql_tables_null_handle` stays `dm` and is
  never replayed. `SQLTablesW` does not touch the capture or the ANSI result.
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `set_env_attr_invalid_attribute`, `connect_empty_connection_string`, and
  `diag_rec_iteration` are unchanged.
- The Power BI Import fixture's `SQLTablesW` probe is recorded in that
  fixture's `knownMissingFunctions`, not as a data-session replay step
  (`docs/archive/deferred.md`, 2026-12-02), so it does not enter the flex/portable set
  with this change.
- Assertions: direct `assert_eq!` in the ABI test for the return code, the
  `SQLNumResultCols`/`SQLFetch`/`SQLGetData`/`SQLRowCount` result shape, the
  `SQLGetFunctions` answer, and untouched state; `diagnostic_state` for
  `HY090`, `24000`, `HYT00`, and `08S01`. No `step_matches` changes.

## Shared-file updates (coder)

- `sdk/abi-tests/exported-symbols.txt`: add `"SQLTablesW"` beside
  `"SQLTables"`. `sdk/abi-tests/tests/export_table.rs` compares the actual DLL
  export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` then covers the
  symbol. Add `TablesWFn` and `tables_w_through_the_dll`.
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/developer/conformance-matrix.md`: title "the 45 exports" -> "the 46 exports"
  (line 1); add a `SQLTablesW` row after `SQLTables` (line 57) with UTF-16LE
  filters, `SQLWCHAR`-counted `NameLength1..4`, a null pointer as the
  unconstrained filter and `""` matching only the empty name, a negative length
  other than `SQL_NTS` as `HY090`, the open-cursor `24000` gate before the
  length checks, the identical five-column result set, and the inherited
  `HYT00`/`HY000`/`08S01` mapping; reference-derived, ABI
  `tables_w_through_the_dll`. Extend the no-capture note (lines 95-101) from
  nine to ten wide entrypoints and name `SQLTablesW`; state that its lengths
  are `SQLWCHAR` units like `SQLDescribeColW`/`SQLGetDiagRecW`.
- `docs/handoff.md`: "45 exports" -> 46 (line 29); add `SQLTablesW` to the
  surface list (line 34) and to both wide lists (lines 39-42); change "nine
  Phase 5 wide entrypoints" to ten. The replay counts (213 passed, 3 pending,
  0 failed) are unchanged.
- `DEVELOPMENT.md`: "the 45 exports" -> 46 (line 175); the ABI test row `28`
  -> `29` (line 144); mention `SQLTablesW` beside `SQLTables` in the module
  notes if listed.
- `docs/archive/roadmap.md`: Phase 5 ledger line (line 713) — add `SQLTablesW` to the
  landed wide list; keep "the remaining wide entrypoints remain".
- `sdk/src/odbc/ffi/mod.rs`: add `SQLTablesW` to the `statement` re-export
  list (lines 32-37).
- `sdk/src/odbc/functions.rs`: **no change.** `SQL_API_SQLTABLES` (54) covers
  both symbols and is already `true`.
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 38)`. Update the comment (lines 142-145) to "46
  exported symbols over 36 supported ids (the ten W symbols share ids 6, 7, 8,
  11, 19, 41, 45, 54, 1010, and 1011)".
- `sdk/src/odbc/ffi/statement.rs`: add `SQLTablesW` beside the ANSI entrypoint
  under `guard_with_handle` + the same handle/connection/cursor/filter order;
  add a `read_wide_filter` (null -> `None`; else `read_wide_string` with the
  `SQLSMALLINT` length widened) so a null pointer ignores its length exactly as
  ANSI does; reuse the existing `get_tables` request, `begin_catalog_call`, and
  `install_catalog_result`. No protocol change.
- `.claude/rules/odbc-behavior.md` (outside this spec's edit scope): the
  `SQLTables` paragraph still ends "The ANSI entrypoint only; the wide form is
  Phase 5" and the file says nine wide entrypoints (two places). Update the
  paragraph and the count/list with `SQLTablesW` (UTF-16LE filters,
  `SQLWCHAR`-counted `NameLength1..4`, null unconstrained vs `""` matching only
  the empty name, negative other than `SQL_NTS` `HY090`); route it through the
  architect if the coder does not own that file.

## Conflicts / pending

- **Empty-schema schema enumeration is backend-side; no wide fixture change.**
  The phase-4 decision (`SchemaName=""` with `TableName=""` under a concrete
  catalog returns one schema row; `SchemaName=""` with a null `TableName` stays
  0 rows; `("%", "", "")` keeps `SQL_ALL_CATALOGS` precedence) lives in the
  sidecar. `SQLTablesW` forwards the identical decoded filters and installs the
  same result set, so no filter bytes or expected returns differ. No wide
  scenario passes the empty-schema **and** empty-table pair —
  `tables_w_empty_string_vs_null` passes each empty filter with the others null,
  where the boundary keeps 0 rows — so its rows and returns are unchanged. No
  new `ScenarioDefinition`, ABI step, or golden-list entry is needed.

- **No SQL Server capture exists** for `SQLTablesW`; the ANSI `sql_tables_*`
  captures and the direct-FFI ABI test are the only oracle. The capture-based
  replay set is unchanged.
- **The function page is silent on the null-pointer rule.** The Arguments
  section states only the empty-string semantics; the reference-only
  `sql_tables_all`/`sql_tables_null_vs_empty` captures and the landed ANSI host
  (`read_filter`) define null as the unconstrained filter. The wide form
  mirrors ANSI; this is a documented reference gap, not a capture conflict.
- **`HY009` applies only under effective `SQL_ATTR_METADATA_ID = SQL_TRUE`.**
  The attribute is now supported (phase 5, reference-derived no-capture
  scenarios); the capture and this wide fixture keep the `SQL_FALSE` default,
  where null is the unconstrained filter.
- **`SQL_ALL_CATALOGS`/`SQL_ALL_SCHEMAS`/`SQL_ALL_TABLE_TYPES` enumeration is
  backend-owned.** The mock does not implement those special forms; they are
  not tested here (the same limitation applies to ANSI `SQLTables`).
- **The mock cannot echo catalog filter arguments.** `MOCK_SIDECAR_REPORT`
  logs only `request get_tables`, so no ABI step asserts the forwarded string
  bytes. The pattern, empty/null, value-list, and unit-count steps prove the
  decoded filters reached the backend through their result sets.
- **Non-ASCII filters cannot be positively staged.** The mock's LIKE matcher
  operates on decoded `String`s but the sample catalog names are ASCII, so a
  non-ASCII pattern yields an empty result and cannot prove exact code-point
  round-tripping. The ABI test asserts ASCII text and unit counts; the UTF-16
  decode itself is covered by `strings.rs::wide_nts_reads_up_to_the_nul` and
  `wide_non_ascii_round_trips`.
- **A malformed but successful catalog reply is still `HY000`-deferred**
  (`docs/archive/deferred.md`, 2026-12-03, open). There is no mock mode for it; the
  wide form inherits the ANSI gap and is not tested for it here.
- **The `HY090` "maximum length exceeded" row is unreachable** through
  `SQLSMALLINT` lengths (resolved decision 2) and is not tested.
