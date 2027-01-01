# SQLColumnPrivilegesW (Phase 5)

## Reference

- [SQLColumnPrivileges function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolumnprivileges-function?view=sql-server-ver17)
  (fetched 2026-12-06; source of the digest: the Syntax block, the four name
  arguments and their `NameLength` rules, the literal-versus-pattern split, the
  required `TableName`, the `SQL_ATTR_METADATA_ID` notes, the Returns line, the
  complete Diagnostics/SQLSTATE table, and the Comments on the ordering, the
  renames, and the eight-column result set)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  (fetched 2026-12-06; states count-of-characters versus count-of-bytes, defines
  count-of-characters as WCHAR (16-bit words) for Unicode functions, and lists
  `SQLColumnPrivileges` among the functions with ANSI and W versions)
- Windows SDK `um/sql.h` (10.0.26100.0) for `SQLWCHAR` (16-bit on Windows),
  `SQLSMALLINT`, `SQLRETURN`, and `SQL_NTS`; `um/sqlext.h` for the catalog
  SQLSTATEs.

This is a **reference-derived spec**. There is no SQL Server capture for the
wide entrypoint: the SQL Server ANSI driver exports no W entrypoint, CI has no
SQL Server, and `SQLColumnPrivileges` is a sidecar-backed catalog function whose
captured rows are SQL-Server-specific. **Decision:** no `ScenarioDefinition` is
added, `tools/sqlserver-baseline/Scenarios/ColumnPrivilegesScenarios.cs` is not
edited, no baseline capture is run, and `REQUIRED_SCENARIOS` in
`test-harness/src/function_baselines.rs` is unchanged;
`test-data/expected/function-baselines.json` and `test-data/expected/*` are
unchanged. The precedents are
`docs/test-specs/phase-5/sql-column-privileges.md` (the landed ANSI behavior this
form mirrors), `docs/test-specs/phase-5/sql-table-privileges-w.md` (the most
recent equivalent wide catalog form and the spec shape), and
`docs/test-specs/phase-5/sql-columns-w.md` (`read_wide_filter`,
`SQLWCHAR`-counted `NameLength`, null versus empty, the open-cursor gate). The
test of record is the direct-FFI ABI test
`column_privileges_w_through_the_dll`; the capture-based replay set,
`PENDING_REPLAY` table, and golden list are unchanged.

The target is `SQLColumnPrivilegesW` only (D18). The ANSI `SQLColumnPrivileges`
is landed on `main` (PR #153, commit `1816c55`;
`sdk/src/odbc/ffi/statement.rs`, shared body `column_privileges` at line 3458,
ANSI export at line 3605) and is the behavioral template: it validates the
handle and connection, runs the open-cursor gate, reads catalog and schema, then
the required `TableName` (null -> `HY009`) and its length, then the column
pattern, and forwards the four filters in a `get_column_privileges` request
(envelope field 34), installing the reply's eight-column `Result` and first
`Page`. The wide form changes only the boundary: the four name pointers are
`SQLWCHAR *` (UTF-16LE) and `NameLength1..4` count `SQLWCHAR` (16-bit) units. No
protocol frame or request field is added and the sidecar is unaware of the
width.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Summary

**SQLColumnPrivileges** returns a list of columns and associated privileges for
the specified table. The driver returns the information as a result set on the
specified *StatementHandle*.

### Syntax

```cpp
SQLRETURN SQLColumnPrivileges(  
     SQLHSTMT      StatementHandle,  
     SQLCHAR *     CatalogName,  
     SQLSMALLINT   NameLength1,  
     SQLCHAR *     SchemaName,  
     SQLSMALLINT   NameLength2,  
     SQLCHAR *     TableName,  
     SQLSMALLINT   NameLength3,  
     SQLCHAR *     ColumnName,  
     SQLSMALLINT   NameLength4);  
```

The wide form `SQLColumnPrivilegesW` substitutes `SQLWCHAR *` for each of the
four name pointers; the four `NameLength` arguments stay `SQLSMALLINT` and count
`SQLWCHAR` units (see "Unicode argument units").

### Arguments

*StatementHandle* [Input] Statement handle.

*CatalogName* [Input] Catalog name. If a driver supports names for some catalogs
but not for others,such as when the driver retrieves data from different DBMSs,
an empty string ("") denotes those catalogs that do not have names.
*CatalogName* cannot contain a string search pattern.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*CatalogName* is treated as an identifier and its case is not significant. If it
is SQL\_FALSE, *CatalogName* is an ordinary argument; it is treated literally,
and its case is significant. For more information, see [Arguments in Catalog
Functions](../develop-app/arguments-in-catalog-functions).

*NameLength1* [Input] Length in characters of \**CatalogName*.

*SchemaName* [Input] Schema name. If a driver supports schemas for some tables
but not for others, such as when the driver retrieves data from different DBMSs,
an empty string ("") denotes those tables that do not have schemas.
*SchemaName* cannot contain a string search pattern.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*SchemaName* is treated as an identifier. If it is SQL\_FALSE, *SchemaName* is an
ordinary argument; it is treated literally, and its case is significant.

*NameLength2* [Input] Length in characters of \**SchemaName*.

*TableName* [Input] Table name. This argument cannot be a null pointer.
*TableName* cannot contain a string search pattern.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*TableName* is treated as an identifier and its case is not significant. If it
is SQL\_FALSE, *TableName* is an ordinary argument; it is treated literally, and
its case is significant.

*NameLength3* [Input] Length in characters of \**TableName*.

*ColumnName* [Input] String search pattern for column names.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*ColumnName* is treated as an identifier and its case is not significant. If it
is SQL\_FALSE, *ColumnName* is a pattern value argument; it is treated literally,
and its case is significant.

*NameLength4* [Input] Length in characters of \**ColumnName*.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING, SQL\_ERROR, or
SQL\_INVALID\_HANDLE.

### SQLSTATE (Diagnostics)

When **SQLColumnPrivileges** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLColumnPrivileges** and explains each one in the context of this function;
the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the
Driver Manager. The return code associated with each SQLSTATE value is
SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was open on the *StatementHandle,* and **SQLFetch** or **SQLFetchScroll** had been called. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL\_NO\_DATA, and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL\_NO\_DATA. A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | The *TableName* argument was a null pointer. The SQL\_ATTR\_METADATA\_ID statement attribute was set to SQL\_TRUE, the *CatalogName* argument was a null pointer, and the SQL\_CATALOG\_NAME *InfoType* returns that catalog names are supported. (DM) The SQL\_ATTR\_METADATA\_ID statement attribute was set to SQL\_TRUE, and the *SchemaName* or *ColumnName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the name length arguments was less than 0 but not equal to SQL\_NTS. The value of one of the name length arguments exceeded the maximum length value for the corresponding name. (See "Comments.") |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A catalog name was specified, and the driver or data source does not support catalogs. A schema name was specified, and the driver or data source does not support schemas. A string search pattern was specified for the column name, and the data source does not support search patterns for that argument. The combination of the current settings of the SQL\_CONCURRENCY and SQL\_CURSOR\_TYPE statement attributes was not supported by the driver or data source. The SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_VARIABLE, and the SQL\_ATTR\_CURSOR\_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Comments (ordering, renames, result set)

**SQLColumnPrivileges** returns the results as a standard result set, ordered by
TABLE\_CAT, TABLE\_SCHEM, TABLE\_NAME, COLUMN\_NAME, and PRIVILEGE.

Note

**SQLColumnPrivileges** might not return privileges for all columns. For
example, a driver might not return information about privileges for
pseudo-columns, such as Oracle ROWID. Applications can use any valid column,
regardless of whether it is returned by **SQLColumnPrivileges**.

The lengths of VARCHAR columns are not shown in the table; the actual lengths
depend on the data source. To determine the actual lengths of the CATALOG\_NAME,
SCHEMA\_NAME, TABLE\_NAME, and COLUMN\_NAME columns, an application can call
**SQLGetInfo** with the SQL\_MAX\_CATALOG\_NAME\_LEN,
SQL\_MAX\_SCHEMA\_NAME\_LEN, SQL\_MAX\_TABLE\_NAME\_LEN, and
SQL\_MAX\_COLUMN\_NAME\_LEN options.

Note

For more information about the general use, arguments, and returned data of ODBC
catalog functions, see [Catalog Functions](../develop-app/catalog-functions).

The following columns have been renamed for ODBC 3.*x*. The column name changes
do not affect backward compatibility because applications bind by column number.

| ODBC 2.0 column | ODBC 3.*x*column |
| --- | --- |
| TABLE\_QUALIFIER | TABLE\_CAT |
| TABLE\_OWNER | TABLE\_SCHEM |

The following table lists the columns in the result set. Additional columns
beyond column 8 (IS\_GRANTABLE) can be defined by the driver. An application
should gain access to driver-specific columns by counting down from the end of
the result set rather than specifying an explicit ordinal position. For more
information, see [Data Returned by Catalog
Functions](../develop-app/data-returned-by-catalog-functions).

| Column name | Column number | Data type | Comments |
| --- | --- | --- | --- |
| TABLE\_CAT (ODBC 1.0) | 1 | Varchar | Catalog identifier; NULL if not applicable to the data source. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have catalogs. |
| TABLE\_SCHEM (ODBC 1.0) | 2 | Varchar | Schema identifier; NULL if not applicable to the data source. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have schemas. |
| TABLE\_NAME (ODBC 1.0) | 3 | Varchar not NULL | Table identifier. |
| COLUMN\_NAME (ODBC 1.0) | 4 | Varchar not NULL | Column name. The driver returns an empty string for a column that does not have a name. |
| GRANTOR (ODBC 1.0) | 5 | Varchar | Name of the user who granted the privilege; NULL if not applicable to the data source. For all rows in which the value in the GRANTEE column is the owner of the object, the GRANTOR column will be "\_SYSTEM". |
| GRANTEE (ODBC 1.0) | 6 | Varchar not NULL | Name of the user to whom the privilege was granted. |
| PRIVILEGE (ODBC 1.0) | 7 | Varchar not NULL | Identifies the column privilege. May be one of the following (or others supported by the data source when implementation-defined): SELECT: The grantee is permitted to retrieve data for the column. INSERT: The grantee is permitted to provide data for the column in new rows that are inserted into the associated table. UPDATE: The grantee is permitted to update data in the column. REFERENCES: The grantee is permitted to refer to the column within a constraint (for example, a unique, referential, or table check constraint). |
| IS\_GRANTABLE (ODBC 1.0) | 8 | Varchar | Indicates whether the grantee is permitted to grant the privilege to other users; "YES", "NO", or "NULL" if unknown or not applicable to the data source. A privilege is either grantable or not grantable, but not both. The result set returned by **SQLColumnPrivileges** will never contain two rows for which all columns except the IS\_GRANTABLE column contain the same value. |

### Argument rules (from Arguments and Comments)

- **`CatalogName`, `SchemaName`, and `TableName` are literal values;
  `ColumnName` is a string search pattern.** "*CatalogName* cannot contain a
  string search pattern"; "*SchemaName* cannot contain a string search pattern";
  "*TableName* cannot contain a string search pattern"; "*ColumnName* [Input]
  String search pattern for column names."
- **`TableName` is required.** "This argument cannot be a null pointer." The
  `HY009` row lists "The *TableName* argument was a null pointer." without
  `(DM)`.
- **The other three names may be null.** The unsuffixed `HY009` clauses for
  `CatalogName`/`SchemaName`/`ColumnName` require `SQL_ATTR_METADATA_ID` to be
  `SQL_TRUE`.
- **Empty string.** "an empty string ("") denotes those catalogs that do not
  have names" (`CatalogName`); "an empty string ("") denotes those tables that
  do not have schemas" (`SchemaName`). For `TableName` (literal) and
  `ColumnName` (pattern), `""` matches only the empty name.
- **`SQL_ATTR_METADATA_ID` is implemented** at statement and connection scope
  (phase 5; `docs/test-specs/phase-5/sql-attributes.md`), default `SQL_FALSE`.
  "If it is SQL\_FALSE, *CatalogName* is an ordinary argument; it is treated
  literally, and its case is significant" (the same for the other three); under
  `SQL_TRUE` all four are identifiers.
- **Result-set order.** "ordered by TABLE\_CAT, TABLE\_SCHEM, TABLE\_NAME,
  COLUMN\_NAME, and PRIVILEGE."
- **Result columns.** "Additional columns beyond column 8 (IS\_GRANTABLE) can be
  defined by the driver." The eight columns are `TABLE_CAT`, `TABLE_SCHEM`,
  `TABLE_NAME`, `COLUMN_NAME`, `GRANTOR`, `GRANTEE`, `PRIVILEGE`,
  `IS_GRANTABLE`, in that order.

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

`SQLColumnPrivileges` is in that page's list of functions that support both
Unicode (W) and ANSI (A) versions: "**SQLBrowseConnect** **SQLColAttribute**
**SQLColAttributes** **SQLColumnPrivileges** **SQLColumns** **SQLConnect** ...".

## Resolved decisions

These decisions are reference-derived (there is no capture for the wide
entrypoint) and follow the landed ANSI behavior unless the boundary differs.

### 1. `NameLength1..4` count `SQLWCHAR` units (16-bit words), not bytes

The function page defines each as "Length in characters of
\**CatalogName*/...". The Unicode page says that for "Unicode functions that
always return or take strings or length arguments, the arguments are passed as
count-of-characters", and that "Count-of-characters refers to ... the number of
WCHAR (16-bit words) for UNICODE functions." `SQLColumnPrivilegesW` takes only
string/length arguments (no server length information and no opaque
transfer-size argument), so it is not the `SQLGetInfoW` count-of-bytes
exception. Therefore:

- Each `NameLengthN` is the `SQLWCHAR` count of the corresponding buffer,
  including or excluding the NUL as the application chooses (a positive length
  selects that many units; `SQL_NTS` scans to the NUL).
- A non-BMP character is a surrogate pair and counts as two units.
- The ANSI form counts bytes in the active code page (its `SQLCHAR` length).

Consequence for the ABI test: `TableName` `customers` with `NameLength3 == 9`
selects the 28 `customers` privilege rows. A reader that treated the 9 as a byte
count over the UTF-16 buffer would consume only four or five units
(`cust...`, an unknown table) and return zero rows. Step 8 pins the decision.

### 2. `SQL_NTS` and negative lengths

- `SQL_NTS` (-3) scans to the first NUL unit, bounded by the host's
  `MAX_STRING_UNITS` (524,288 units).
- Any other negative length is `SQL_ERROR`/`HY090` ("(DM) The value of one of
  the name length arguments was less than 0 but not equal to SQL\_NTS"), for a
  non-null name pointer. The wide form reuses
  `statement.rs::read_wide_filter` -> `strings.rs::read_wide_string`, mirroring
  the ANSI host's `read_filter` path.
- A positive length, including 0, selects exactly that many units without
  scanning.
- `NameLength` is `SQLSMALLINT`, so its largest positive value (32,767) is below
  the host's 524,288-unit cap; the reference's second `HY090` row ("exceeded the
  maximum length") is **unreachable** through this ABI and is not tested. The
  ANSI form has the same property.

### 3. Null pointer versus empty string; `TableName` is required

The ANSI host reads the optional names with `read_filter`, which checks the
pointer first:

```rust
if pointer.is_null() {
    return Ok(None);
}
```

so **a null optional name pointer ignores its `NameLength` entirely**, including
a negative value. A non-null pointer is read with its length: a positive 0 or an
`SQL_NTS` on an empty buffer yields the empty string. `ColumnName` is the only
pattern; an empty pattern matches only the empty column name.

`TableName` is different: after the catalog and schema reads, the ANSI host
checks `table_name.is_null()` and posts `HY009` **before reading its length**.
The wide form must keep that check at the same point:

- `CatalogName`/`SchemaName`/`ColumnName` null -> `None` (unconstrained), length
  ignored.
- `TableName` null -> `SQL_ERROR`/`HY009`, whatever its length (including
  `SQL_NTS` or a negative value).
- A non-null `TableName` -> `Some(read_wide_string(pointer, length))`; its own
  negative length is `HY090`; `""` is a present empty literal and matches only
  the empty table name.

Semantics in the mock sample catalog: one `dbo` schema, two tables
(`customers`, `orders`) with seven columns each (fourteen total), and four
column privileges per column (`INSERT`, `REFERENCES`, `SELECT`, `UPDATE`, in
that order), granted by and to `dbo` with `IS_GRANTABLE` `YES`. The sample
catalog is NULL, so only a null catalog matches; the schema and table names are
literals and `ColumnName` is the only pattern.

Because `TableName` is required and literal, the widest result through this
entrypoint is one table: `customers` yields 28 rows, ordered by column name
(`active`, `country`, `created_at`, `credit_limit`, `customer_id`, `name`,
`rating`) and then privilege (`INSERT`, `REFERENCES`, `SELECT`, `UPDATE`). The
mock has no catalog, so `CatalogName` `""` matches nothing; `""` schema, table,
and column match only the empty name.

### 4. Ordered argument reads

The ANSI operation is evaluated left to right: handle, connection, clear
diagnostics, open-cursor gate, catalog, schema, **`TableName` null check**, table
length, column, environment, request. The relative order among the same
`HY090` failures is **not observable**; what is observable is:

- `SQL_INVALID_HANDLE` (null, wrong-type, stale/freed, disconnected) precedes
  everything and carries no diagnostic.
- The open-cursor `24000` check precedes the filter reads and the `HY009` check,
  so an open cursor with a null `TableName` or a negative length is `24000`.
- A bad catalog or schema length is `HY090` before the `TableName` null check;
  a null `TableName` is `HY009` before the table-length and column reads.
- The filter reads precede the `get_env` lookup (`08001`) and the request, so a
  bad length or a null `TableName` sends no `get_column_privileges` frame.

### 5. `HY009`: the required `TableName`, plus `SQL_TRUE` identifiers

The reference's `HY009` row has one driver clause and two `(DM)` clauses:

- **Always produced:** the unsuffixed "The *TableName* argument was a null
  pointer." This host enforces it (the ANSI capture agrees).
- **Produced under effective `SQL_ATTR_METADATA_ID = SQL_TRUE`:** the clauses
  for a null `CatalogName`/`SchemaName`/`ColumnName` (`CatalogName` included
  because `SQL_CATALOG_NAME` returns `"Y"`). `SQL_ATTR_METADATA_ID` is
  implemented at statement and connection scope (phase 5; the sidecar resolves
  statement setting, else connection setting, else `SQL_FALSE`), so this wide
  fixture keeps the captured `SQL_FALSE` default where those three names may be
  null; the `SQL_TRUE` identifier and `HY009` paths are the reference-derived
  phase-5 scenarios (`column_privileges_metadata_id_true_*`,
  `wide_metadata_id_true_identifier_semantics`). The wide form mirrors ANSI.

### 6. Cursor state: an open cursor is `24000`, before any state change

The ANSI host checks `handles::lock(&stmt.result).is_some()` after clearing
diagnostics and before reading the filters or checking the required table name.
The reference's `24000` row covers both "`SQLFetch` was called" and "`SQLFetch`
had not been called"; the host reports `24000` for any open cursor. The open
cursor is not replaced or closed. The wide form must apply the same check at the
same point.

### 7. `SQLDisconnect` leaves a disconnected statement, not `08003`

`SQLDisconnect` invalidates the connection's live statement handles (D1), so a
call on a previously live statement is `SQL_INVALID_HANDLE`, never `08003`.
`08003` is not produced by `SQLColumnPrivileges` in any reachable state (a
statement cannot be allocated without an open connection). The wide form
inherits this.

### 8. Result-set handling is unchanged

`SQLColumnPrivilegesW` writes no application buffer. A successful call installs
the sidecar reply's eight-column `Result` and first `Page` through the same
`install_catalog_result` path as ANSI, so `SQLNumResultCols`, `SQLFetch`,
`SQLGetData`, `SQLBindCol`, `SQLDescribeCol`, `SQLColAttribute`, and
`SQLRowCount` read it exactly as they do after ANSI `SQLColumnPrivileges`. The
columns, in order, are `TABLE_CAT`, `TABLE_SCHEM`, `TABLE_NAME`, `COLUMN_NAME`,
`GRANTOR`, `GRANTEE`, `PRIVILEGE`, `IS_GRANTABLE`. The reference explicitly
permits additional driver-defined columns beyond column 8. Truncation is a
`SQLGetData`/`SQLBindCol` concern, not a `SQLColumnPrivilegesW` concern; no
`01004` is posted by this function. Later pages are fetched through the existing
`fetch` request keyed by `(connection_id, statement_id)`.

The mock's reply declares the six name columns `SQL_WVARCHAR` and
`PRIVILEGE`/`IS_GRANTABLE` `SQL_VARCHAR`; the host installs that metadata
unchanged. The SQL Server ANSI capture has the same character family (see
"Conflicts / pending").

### 9. Sidecar mapping is inherited unchanged

- The request is the existing `GetColumnPrivilegesRequest`
  (`catalog`/`schema`/`table`/`column` proto3-optional, `max_rows = PAGE_SIZE`)
  in the `get_column_privileges = 34` frame; the wide form forwards the decoded
  UTF-16 filters to the same UTF-8 protobuf fields the ANSI form fills. The
  required `TableName` is always present on the wire.
- A sidecar rejection is mapped from the operation reply's `sql_state` (empty ->
  `HY000`); the mock's `column-privileges-fail` mode mirrors the other catalog
  failures.
- An unexpected response (not an `Operation`) is `HY000`.
- A transport failure is `08S01` and shuts the sidecar down.
- A successful reply installs the catalog result; a failure leaves the statement
  idle (`begin_catalog_call` already cleared the query, prepared state, result,
  and IRD before the request).
- `get_env` failing (environment token missing) is `08001`; this is a defensive
  path and is not staged.
- No protocol, sidecar, mock, or sample change is required: the backend already
  answers `get_column_privileges`, and the width is a host-boundary concern.

### 10. `SQLGetFunctions` id

`SQL_API_SQLCOLUMNPRIVILEGES` is **56** (`sdk/src/odbc/functions.rs`, line 119)
and is already `true` after the ANSI slice. The wide symbol shares id 56 with
the ANSI symbol, exactly as the other wide symbols share their ANSI ids. The
supported bitmap and the individual answers do not change; only the export
count and the wide-id comment in
`test-harness/tests/connection_get_functions.rs` need updating. The wide export
adds no new id.

### 11. Literal catalog/schema/table versus pattern column is backend-owned

The host forwards the four filters verbatim; the mock owns the matching. The
mock models the sample catalog as NULL and the schema as `dbo`, so:

- Any non-null `CatalogName` (literal or `%`) yields zero rows; the
  literal-versus-pattern distinction for the catalog cannot be positively
  staged.
- `SchemaName` `dbo` matches; `d%` is a literal and matches nothing, proving the
  literal rule.
- `TableName` `customers` matches; `custom%` is a literal and matches nothing,
  proving the literal rule.
- `ColumnName` `cust%` matches `customer_id` and `ratin_` matches `rating`,
  proving the pattern and `_` as one character.

## Host behavior contract

`SQLColumnPrivilegesW` mirrors ANSI `SQLColumnPrivileges`; only the four name
pointers and their lengths change. Validation and call order, checked in this
order:

1. **Handle.** `guard_with_handle(SQL_HANDLE_STMT, ...)`; null, wrong-type,
   bogus, or stale/freed token -> `SQL_INVALID_HANDLE`, no diagnostic.
2. **Connection.** Resolve the statement's DBC; a disconnected connection ->
   `SQL_INVALID_HANDLE` (the state `SQLDisconnect` leaves behind, D1). Not
   `08003`.
3. **Clear diagnostics** (`stmt.diags.clear()`).
4. **Open cursor.** A result currently installed on the statement ->
   `SQL_ERROR`/`24000`, before reading any filter or changing state.
5. **Read catalog and schema** with `read_wide_filter`: null -> `None`;
   otherwise `SQL_NTS` scans, a negative other than `SQL_NTS` ->
   `SQL_ERROR`/`HY090` (nothing written, no request), a positive length selects
   that many units.
6. **Required table.** A null `TableName` -> `SQL_ERROR`/`HY009` before its
   length is read. Otherwise read it like the other names; its own negative
   length -> `HY090`; `""` is a present empty literal.
7. **Read the column pattern** with `read_wide_filter`: null -> `None`;
   otherwise `SQL_NTS` scans, a negative other than `SQL_NTS` -> `HY090`, a
   positive length selects that many units.
8. **Environment.** Missing environment -> `SQL_ERROR`/`08001` (defensive).
9. **Begin the catalog call**: clear the prepared query, prior result, row
   count, and IRD (`stmt.begin_catalog_call()`).
10. **Request.** Send `GetColumnPrivilegesRequest { connection_id,
    statement_id, catalog, schema, table, column, max_rows: PAGE_SIZE }`
    through the existing `get_column_privileges` frame; on success install
    `Result`/first `Page` (`install_catalog_result`); map a failure as in
    resolved decision 9.

The wide form forwards the decoded UTF-16 filters to the same UTF-8 protobuf
fields the ANSI form fills (`catalog`/`schema`/`column` optional, `table` always
present), so the backend's literal/pattern semantics and the mock's
`filtered_column_privileges` are unchanged.

### SQLSTATEs this slice can produce

- **Produced by `SQLColumnPrivilegesW`:** `HY009` (null `TableName`), `HY090` (a
  non-null name pointer with a negative length other than `SQL_NTS`), `24000`
  (open cursor), and the inherited sidecar states `HY000`, `08S01` (plus a
  backend-supplied state such as `HYT00` in the `column-privileges-fail` mock
  mode).
- **Return code only:** `SQL_INVALID_HANDLE` (null, wrong-type, stale/freed, or
  disconnected statement), with no diagnostic.
- **Defensive/inherited:** `08001` from the host's environment-unavailable
  mapping.
- **Not produced:** `01000`, `01004`, `40001`, `40003`, `HY001`, `HY008`,
  `HY010`, `HY013`, `HY117`, `HYC00`, `HYT01`, `IM001`, `IM017`, and `IM018` —
  no async, cancel, suspended-transaction, catalog-unsupported, or
  pattern-unsupported path exists in this host-local/sidecar-backed slice, and
  the fixture never sets `SQL_ATTR_METADATA_ID` (the `SQL_TRUE` identifier path
  is the phase-5 scenario, not a wide row here).
  `SQL_STILL_EXECUTING` (a return code, not a SQLSTATE) is likewise never
  returned. `HY009`'s `SQL_ATTR_METADATA_ID` clauses are not produced in this
  `SQL_FALSE` wide fixture (resolved decision 5); they belong to the phase-5
  `SQL_TRUE` identifier scenarios.

## Scenarios

No `ScenarioDefinition` is added: the sidecar channel already exists and is
captured through ANSI `SQLColumnPrivileges` (`sql_column_privileges_*`), and no
SQL Server capture exists for the wide entrypoint. Each row is a host/ABI test
scenario, classified for replay. All rows are exercised in
`sdk/abi-tests/tests/catalog.rs::column_privileges_w_through_the_dll` (plus
`exports_all_entrypoints` for the export surface). The spec methods are
`column_privileges` (ANSI) and `column_privileges_w` (wide).

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `column_privileges_w_result_columns` | `TableName` `customers` with the other filters null returns the eight reference columns (`TABLE_CAT` through `IS_GRANTABLE`: six `SQL_WVARCHAR`, two `SQL_VARCHAR`), row count `-1`, and clear diagnostics. | none / portable | ABI 1 |
| `column_privileges_w_rows` | The same call returns 28 rows ordered by column then privilege: seven `customers` columns (`active`, `country`, `created_at`, `credit_limit`, `customer_id`, `name`, `rating`) each with `INSERT`, `REFERENCES`, `SELECT`, `UPDATE`; NULL `TABLE_CAT`, `dbo` schema/grantor/grantee, `IS_GRANTABLE` `YES`. | none / portable | ABI 2 |
| `column_privileges_w_matches_ansi` | The wide call installs the same eight columns and the same 28 rows as ANSI `SQLColumnPrivileges`. | none / portable | ABI 3 |
| `column_privileges_w_catalog_literal` | Non-null catalog filters (`flex_odbc_test`, `""`, `fl%`) are forwarded and match nothing in the NULL-catalog sample; null is unconstrained. | none / portable | ABI 4 |
| `column_privileges_w_schema_literal` | `SchemaName` `dbo` returns 28 rows; `d%` (literal), an unknown schema, and `""` return none. | none / portable | ABI 5 |
| `column_privileges_w_table_literal` | `TableName` `customers` returns 28 rows; `custom%` (literal), an unknown table, and `""` return none. | none / portable | ABI 6 |
| `column_privileges_w_column_pattern` | `ColumnName` `name`, `cust%`, and `ratin_` each return four rows; an unknown column and `""` return none. | none / portable | ABI 7 |
| `column_privileges_w_length_counts_wchar_units` | `TableName` `customers` with `NameLength3` 9 selects 28 rows, pinning `SQLWCHAR`-unit counting (a byte reading reads `cust...`, zero rows). | none / portable | ABI 8 |
| `column_privileges_w_required_table_name` | A null `TableName` is `HY009` even with a bad column length; a bad catalog or schema length is `HY090` before the required-name check; nothing is installed and no request is sent. | none / portable | ABI 9 |
| `column_privileges_w_null_vs_empty` | The optional names are unconstrained when null (28 rows); `""` for catalog, schema, or column matches only the empty name (zero rows); `""` `TableName` is a present empty literal (zero rows). | none / portable | ABI 10 |
| `column_privileges_w_negative_name_length` | Each non-null name pointer with `-5` is `HY090`, installs nothing, and sends no request. | none / portable | ABI 11 |
| `column_privileges_w_null_pointer_ignores_length` | The three optional pointers null with `NameLength` `-5` succeed and are unconstrained (28 rows); a null `TableName` with `-5` is `HY009`, not success. | none / portable | ABI 12 |
| `column_privileges_w_cursor_state_precedes_arguments` | An open cursor is `24000` even with a null `TableName` or a negative length, and the cursor is untouched. | none / portable | ABI 13 |
| `column_privileges_w_clears_prepared_state` | A successful wide catalog call clears the prepared query, so the next `SQLExecute` is `HY010`. | none / portable | ABI 14 |
| `column_privileges_w_forwards_get_column_privileges` | A successful call sends one `request get_column_privileges` frame; a `HY090` or `HY009` call sends none. | none / portable | ABI 15 |
| `column_privileges_w_sidecar_rejection` | A `column-privileges-fail` rejection is mapped to its SQLSTATE (`HYT00`). | none / portable | ABI 16 |
| `column_privileges_w_transport_failure` | A dead sidecar is `08S01`. | none / portable | ABI 17 |
| `column_privileges_w_get_functions_id` | `SQLGetFunctions` reports id 56 supported for the ANSI/wide pair. | none / portable | ABI 18 |
| `column_privileges_w_invalid_handles` | Null, DBC-as-STMT, freed, and post-disconnect statements are `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates invalid handles before the driver) | ABI 19 |
| `column_privileges_w_export_surface` | `SQLColumnPrivilegesW` is exported and listed in `sdk/abi-tests/exported-symbols.txt`; `exports_all_entrypoints` covers it. | none / portable | ABI surface |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change.

## Expected outcomes

The setup connects with `DSN=mock`; the mock's sample catalog has one `dbo`
schema, two tables with seven columns each, and four column privileges per column
in order (`INSERT`, `REFERENCES`, `SELECT`, `UPDATE`), granted by and to `dbo`,
with `IS_GRANTABLE` `YES` and a NULL catalog. `TableName` is required, so every
successful call names one table. The eight columns are TABLE_CAT, TABLE_SCHEM,
TABLE_NAME, COLUMN_NAME, GRANTOR, GRANTEE (`SQL_WVARCHAR`), PRIVILEGE and
IS_GRANTABLE (`SQL_VARCHAR`). Rows are read with ANSI `SQLGetData`
(`SQL_C_CHAR`); the NULL `TABLE_CAT` cell reports `SQL_NULL_DATA`.

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLColumnPrivilegesW` | `TableName` `customers`; catalog, schema, column null | `SQL_SUCCESS` | — | 8 columns; 28 rows ordered by column then privilege; each row `(NULL, dbo, customers, <column>, dbo, dbo, <privilege>, YES)`; row count `-1`; no diagnostic |
| `SQLColumnPrivileges` (ANSI) | `TableName` `customers`; other filters null | `SQL_SUCCESS` | — | identical 8 columns and 28 rows |
| `SQLColumnPrivilegesW` | `CatalogName` `flex_odbc_test`, `""`, or `fl%`; `TableName` `customers` | `SQL_SUCCESS` | — | 8 columns; no rows; row count 0 (sample catalog is NULL) |
| `SQLColumnPrivilegesW` | `SchemaName` `dbo`; `TableName` `customers` | `SQL_SUCCESS` | — | 28 rows |
| `SQLColumnPrivilegesW` | `SchemaName` `d%`, `""`, or `no_such_schema_xyz` | `SQL_SUCCESS` | — | no rows (literal schema) |
| `SQLColumnPrivilegesW` | `TableName` `customers` | `SQL_SUCCESS` | — | 28 rows |
| `SQLColumnPrivilegesW` | `TableName` `custom%`, `""`, or `no_such_table_xyz` | `SQL_SUCCESS` | — | no rows (literal table; `""` only the empty name) |
| `SQLColumnPrivilegesW` | `ColumnName` `name` | `SQL_SUCCESS` | — | 4 rows for `name` |
| `SQLColumnPrivilegesW` | `ColumnName` `cust%` | `SQL_SUCCESS` | — | 4 rows for `customer_id` |
| `SQLColumnPrivilegesW` | `ColumnName` `ratin_` | `SQL_SUCCESS` | — | 4 rows for `rating` |
| `SQLColumnPrivilegesW` | `ColumnName` `no_such_column_xyz` or `""` | `SQL_SUCCESS` | — | no rows |
| `SQLColumnPrivilegesW` | `TableName` `customers`, `NameLength3` 9 | `SQL_SUCCESS` | — | 28 rows (WCHAR units; a byte reading would read `cust...`) |
| `SQLColumnPrivilegesW` | `TableName` null | `SQL_ERROR` | `HY009` | nothing installed; no `get_column_privileges` frame |
| `SQLColumnPrivilegesW` | `TableName` null + `ColumnName` non-null length `-5` | `SQL_ERROR` | `HY009` | required-name check precedes the column read |
| `SQLColumnPrivilegesW` | `CatalogName` non-null length `-5` + `TableName` null | `SQL_ERROR` | `HY090` | catalog read precedes the required-name check |
| `SQLColumnPrivilegesW` | each non-null name pointer with `-5` (other filters valid) | `SQL_ERROR` | `HY090` | nothing installed; no `get_column_privileges` frame |
| `SQLColumnPrivilegesW` | the three optional names null with `-5`; `TableName` valid | `SQL_SUCCESS` | — | 28 rows (null ignores length) |
| `SQLColumnPrivilegesW` | open cursor, valid filters | `SQL_ERROR` | `24000` | open cursor untouched |
| `SQLColumnPrivilegesW` | open cursor, `TableName` null | `SQL_ERROR` | `24000` | gate precedes `HY009` |
| `SQLColumnPrivilegesW` | after `SQLPrepare`, valid filters | `SQL_SUCCESS` | — | catalog installed; prepared state cleared |
| `SQLExecute` | after the catalog call and `SQLCloseCursor` | `SQL_ERROR` | `HY010` | nothing executed |
| `SQLColumnPrivilegesW` | `column-privileges-fail`, state `HYT00` | `SQL_ERROR` | `HYT00` | mapped from the operation reply |
| `SQLColumnPrivilegesW` | `die-after-connect` | `SQL_ERROR` | `08S01` | sidecar shut down |
| `SQLGetFunctions` | id 56 | `SQL_SUCCESS` | — | `SQL_TRUE` |
| `SQLColumnPrivilegesW` | null / DBC-as-STMT / freed STMT / post-disconnect | `SQL_INVALID_HANDLE` | — | no diagnostic |

## Test plan

### `sdk/abi-tests/tests/catalog.rs::column_privileges_w_through_the_dll`

Mirror `column_privileges_through_the_dll` (line 6064) and the wide-filter shape
of `table_privileges_w_through_the_dll` (line 7575): the same
`CONFIG_ENV_LOCK`, temporary `driver.properties`, `mock_sidecar_path()`,
`library()`, and cleanup. Add:

- `type ColumnPrivilegesWFn = unsafe extern "system" fn(SqlHandle, *mut u16,
  i16, *mut u16, i16, *mut u16, i16, *mut u16, i16) -> SqlReturn;` beside
  `ColumnPrivilegesFn` (line 298) and resolve `b"SQLColumnPrivilegesW\0"`.
- `const SQL_API_SQLCOLUMNPRIVILEGES: u16 = 56;` beside the other id constants.
- Reuse `wide(text) -> Vec<u16>` (line 974), `diagnostic_state` (line 986),
  and the existing ANSI `GetDiagRecFn`.
- Resolve the existing `AllocHandleFn`, `FreeHandleFn`, `SetEnvAttrFn`,
  `DriverConnectFn`, `DisconnectFn`, `ColumnPrivilegesFn` (ANSI),
  `NumResultColsFn`, `DescribeColFn`, `FetchFn`, `GetDataFn`, `CloseCursorFn`,
  `RowCountFn`, `ExecDirectFn`, `PrepareFn`, `ExecuteFn`, and `GetFunctionsFn`.
- Set `MOCK_SIDECAR_REPORT` to a file in the temp dir for the frame-count step;
  the mock logs only `request get_column_privileges` (it never echoes the filter
  values).

Setup: allocate the ENV, set `SQL_ATTR_ODBC_VERSION` to 3, allocate the DBC,
`SQLDriverConnect` with `DSN=mock;` (`SQL_NTS` -3, 128-byte output), allocate
one STMT, and use `wide(...)` buffers for the filters. The mock's sample table
is `customers` (seven columns) or `orders` (seven columns); `TableName` is
required, so no call may pass a null table.

1. **Result columns.** `column_privileges_w(stmt, null, 0, null, 0,
   wide("customers"), -3, null, 0)` -> `SQL_SUCCESS`; `SQLNumResultCols` 8;
   `SQLDescribeCol` 1-8 reports `TABLE_CAT`, `TABLE_SCHEM`, `TABLE_NAME`,
   `COLUMN_NAME`, `GRANTOR`, `GRANTEE`, `PRIVILEGE`, `IS_GRANTABLE`
   (`SQL_WVARCHAR` -9 for 1-6, `SQL_VARCHAR` 12 for 7-8; nullable flags 1, 1,
   0, 0, 1, 0, 0, 1); `SQLRowCount` `-1`; ANSI `SQLGetDiagRec(stmt, 1, ...)` is
   `SQL_NO_DATA` (diagnostics cleared).
2. **Rows and order.** With the cursor from step 1, the helper reads all rows
   with ANSI `SQLGetData` (`SQL_C_CHAR`; `TABLE_CAT` indicator `SQL_NULL_DATA`
   is NULL) and asserts 28 rows ordered by column then privilege: `active`,
   `country`, `created_at`, `credit_limit`, `customer_id`, `name`, `rating`,
   each with `INSERT`, `REFERENCES`, `SELECT`, `UPDATE`; the row shape is
   `(NULL, dbo, customers, <column>, dbo, dbo, <privilege>, YES)`. The next
   `SQLFetch` is `SQL_NO_DATA`. `SQLCloseCursor` -> `SQL_SUCCESS`.
3. **ANSI parity.** ANSI `SQLColumnPrivileges(stmt, null, 0, null, 0,
   b"customers\0", -3, null, 0)` -> `SQL_SUCCESS`; assert the same 8-column
   count and the same 28 rows; close.
4. **Catalog forwarded.** With schema/column null and `TableName` `customers`,
   in turn pass `CatalogName` `wide("flex_odbc_test")` `SQL_NTS`,
   `wide("fl%")` `SQL_NTS`, and `wide("")` `NameLength1` 0 -> each
   `SQL_SUCCESS`, 8 columns, zero rows, `SQLFetch` `SQL_NO_DATA`, row count 0;
   close between calls. A null catalog returns the 28 rows again.
5. **Schema literal.** With catalog/column null and `TableName` `customers`:
   `SchemaName` `wide("dbo")`, `SQL_NTS` -> `SQL_SUCCESS`, 28 rows;
   `wide("d%")`, `wide("")` length 0, and `wide("no_such_schema_xyz")` ->
   zero rows. Close between calls.
6. **Table literal.** With catalog/schema/column null: `TableName`
   `wide("customers")` `SQL_NTS` -> 28 rows; `wide("custom%")`, `wide("")`
   length 0, `wide("")` `SQL_NTS`, and `wide("no_such_table_xyz")` -> zero
   rows. Close between calls.
7. **Column pattern.** With catalog/schema null and `TableName` `customers`:
   `ColumnName` `wide("name")` -> 4 rows (all `name`); `wide("cust%")` -> 4
   rows (all `customer_id`); `wide("ratin_")` -> 4 rows (all `rating`);
   `wide("no_such_column_xyz")` and `wide("")` length 0 -> zero rows. Close
   between calls.
8. **WCHAR-unit length.** `TableName` = `wide("customers")`, `NameLength3`
   **9**, other filters null -> `SQL_SUCCESS`; exactly 28 rows, all
   `customers`. A byte reading would have consumed four or five units
   (`cust...`) and returned zero rows. Close.
9. **Required table name and argument order.** `TableName` null with the other
   filters null -> `SQL_ERROR`, `diagnostic_state` `HY009`; repeat with
   `ColumnName` `wide("x")` and `NameLength4` -5 -> still `HY009` (the required
   check precedes the column read); then `CatalogName` `wide("x")` with
   `NameLength1` -5 and `TableName` null -> `SQL_ERROR`/`HY090` (the catalog
   read precedes the required check). Each failure leaves the statement idle
   (`SQLNumResultCols` -> `SQL_ERROR`/`HY010`) and sends no frame.
10. **Empty string versus null.** In turn, with `TableName` `customers`:
    `CatalogName` `wide("")` length 0 -> zero rows; `SchemaName` `wide("")`
    length 0 -> zero rows; `ColumnName` `wide("")` length 0 -> zero rows; then
    all optional names null -> 28 rows (null is unconstrained). Separately,
    `TableName` `wide("")` length 0 and `SQL_NTS` -> zero rows. Each call closes
    its cursor so the statement is idle for step 11.
11. **Negative lengths.** For catalog, schema, table, and column in turn, pass
    `-5` with a non-null `wide("x")` (or `wide("customers")` for table) and the
    other filters valid -> `SQL_ERROR`, `diagnostic_state` `HY090`. The
    statement stays idle (`SQLNumResultCols` -> `SQL_ERROR`/`HY010`), proving
    nothing was installed. Capture the `request get_column_privileges` line
    count before and after and assert it did not change.
12. **Null pointer ignores the length.** Catalog, schema, and column pointers
    null with `NameLength1`, `NameLength2`, `NameLength4` all `-5`, and
    `TableName` `wide("customers")` `SQL_NTS` -> `SQL_SUCCESS` and 28 rows;
    close. Then `TableName` null with `NameLength3` -5 and the other filters
    null -> `SQL_ERROR`/`HY009` (required, not unconstrained), no frame.
13. **Cursor state precedes the arguments.** ANSI `SQLExecDirect` a two-column
    select (`select customer_id, name from customers order by customer_id`,
    `SQL_NTS`) -> `SQL_SUCCESS` (cursor open, nothing fetched);
    `column_privileges_w` with `TableName` `customers` -> `SQL_ERROR`,
    `diagnostic_state` `24000`; repeat with `TableName` null (which would be
    `HY009`) -> `SQL_ERROR`/`24000`; `SQLNumResultCols` still 2 (the cursor is
    untouched). `SQLCloseCursor` -> `SQL_SUCCESS`.
14. **Prepared state cleared.** ANSI `SQLPrepare` the same select (`SQL_NTS`)
    -> `SQL_SUCCESS`; `column_privileges_w` with `TableName` `customers` ->
    `SQL_SUCCESS`; `SQLCloseCursor` -> `SQL_SUCCESS`; `SQLExecute` ->
    `SQL_ERROR`, `diagnostic_state` `HY010`.
15. **Frames.** With `MOCK_SIDECAR_REPORT` set, count lines equal to
    `"request get_column_privileges"` before and after a successful wide call
    (+1), after a `-5` table-length call (+0), and after a null-`TableName`
    call (+0). The mock does not echo the filter arguments; steps 4-7 are what
    prove the decoded filters reached the backend.
16. **Sidecar rejection.** Set `MOCK_SIDECAR_MODE=column-privileges-fail` and
    `MOCK_SIDECAR_SQLSTATE=HYT00` **before** allocating a second ENV (the mock
    reads its mode at process start), connect a second DBC, allocate a second
    STMT, and call with `TableName` `customers` -> `SQL_ERROR`,
    `diagnostic_state` `HYT00`. Free the second STMT/DBC/ENV and remove the two
    variables.
17. **Transport failure.** Set `MOCK_SIDECAR_MODE=die-after-connect`, allocate
    a third ENV, connect, allocate a STMT, and call with `TableName`
    `customers` -> `SQL_ERROR`, `diagnostic_state` `08S01`. Free the handles and
    remove the variable.
18. **Function id.** ANSI `SQLGetFunctions(dbc, 56, &mut supported)` ->
    `SQL_SUCCESS`, `supported == SQL_TRUE`; the id is shared by both symbols
    and the bitmap is unchanged.
19. **Invalid handles.** `column_privileges_w(null, ...)` ->
    `SQL_INVALID_HANDLE`; `column_privileges_w(dbc, ...)` (a DBC token passed as
    a statement handle) -> `SQL_INVALID_HANDLE`; allocate a second STMT,
    `SQLFreeHandle(STMT, ...)` -> `SQL_SUCCESS`, then call ->
    `SQL_INVALID_HANDLE`; finally `SQLDisconnect` the DBC and call on the
    still-live first STMT -> `SQL_INVALID_HANDLE`. Use `wide("customers")` as
    the table so the handle is the only invalid input. No diagnostic is posted;
    these handles are invalid, so `SQLGetDiagRec` cannot be used to read one.

Cleanup: free the live statement only before disconnect (after disconnect the
handle is already invalid), free the DBC and ENV under the lock, and remove
`FLEX_ODBC_CONFIG`, `MOCK_SIDECAR_REPORT`, `MOCK_SIDECAR_MODE`, and
`MOCK_SIDECAR_SQLSTATE`.

### Export surface

- `sdk/abi-tests/exported-symbols.txt`: add `"SQLColumnPrivilegesW"` after
  `"SQLColumnPrivileges"`. `sdk/abi-tests/tests/export_table.rs` compares the
  actual DLL export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` then covers the
  symbol; no separate
  test body is needed for `column_privileges_w_export_surface`.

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

- `sdk/abi-tests/tests/catalog.rs::column_privileges_through_the_dll` (line
  10770: the eight-column catalog, the required table name, the literal
  catalog/schema/table versus the column pattern, the `HY009`/`HY090` gates, the
  open-cursor `24000` gate, prepared-state clearing, and the invalid handles).
- `test-harness/tests/statement_column_privileges.rs`: the SDK conformance test
  of record for the ANSI channel.
- Captured replay scenarios (unchanged): `sql_column_privileges_all`,
  `sql_column_privileges_catalog`,
  `sql_column_privileges_catalog_no_match`,
  `sql_column_privileges_catalog_percent_literal`,
  `sql_column_privileges_schema`,
  `sql_column_privileges_schema_no_match`,
  `sql_column_privileges_schema_percent_literal`,
  `sql_column_privileges_table`,
  `sql_column_privileges_table_percent_literal`,
  `sql_column_privileges_table_no_match`, `sql_column_privileges_column`,
  `sql_column_privileges_column_pattern_percent`,
  `sql_column_privileges_column_pattern_underscore`,
  `sql_column_privileges_column_no_match`,
  `sql_column_privileges_combined`, `sql_column_privileges_null_vs_empty`,
  `sql_column_privileges_table_name_null`,
  `sql_column_privileges_open_cursor`,
  `sql_column_privileges_after_prepare`,
  `sql_column_privileges_then_metadata`,
  `sql_column_privileges_then_fetch`,
  `sql_column_privileges_after_disconnect`, plus the `dm` scenarios
  `sql_column_privileges_negative_length`,
  `sql_column_privileges_stale_handle`, and
  `sql_column_privileges_null_handle`.

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, `SUPPORTED_CALLS`,
  and `KNOWN_CALLS` are unchanged; the replay runner keeps driving ANSI
  `SQLColumnPrivileges` only (its `column_privileges` mapping at
  `function_baseline_replay.rs`, line 1709, stays as it is).
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). The
  `replayable_scenarios_are_the_expected_set` list is unchanged.
- Every existing `sql_column_privileges_*` scenario keeps its human-declared
  outcome: the twenty-two flex/portable ones (`all`, `catalog`,
  `catalog_no_match`, `catalog_percent_literal`, `schema`, `schema_no_match`,
  `schema_percent_literal`, `table`, `table_percent_literal`, `table_no_match`,
  `column`, `column_pattern_percent`, `column_pattern_underscore`,
  `column_no_match`, `combined`, `null_vs_empty`, `table_name_null`,
  `open_cursor`, `after_prepare`, `then_metadata`, `then_fetch`,
  `after_disconnect`) replay green against the landed ANSI mapping; the three
  `dm` ones (`negative_length`, `stale_handle`, `null_handle`) are never
  replayed. `SQLColumnPrivilegesW` does not touch the capture or the ANSI
  result.
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `set_env_attr_invalid_attribute`, `connect_empty_connection_string`, and
  `diag_rec_iteration` are unchanged; no explicit entry is added because no
  scenario is added.
- The Power BI Import fixture does not probe `SQLColumnPrivilegesW` (there is no
  `knownMissingFunctions` entry and no data-session step), so this change adds
  nothing to that fixture's replay set. Direct replay continues to normalize
  W -> ANSI; this spec adds no W scenario.
- Assertions: direct `assert_eq!` in the ABI test for the return code, the
  `SQLNumResultCols`/`SQLDescribeCol`/`SQLFetch`/`SQLGetData`/`SQLRowCount`
  result shape, the `SQLGetFunctions` answer, and untouched state;
  `diagnostic_state` for `HY009`, `HY090`, `24000`, `HY010`, `HYT00`, and
  `08S01`. No `step_matches` changes.

Per-scenario replay outcome (no capture scenario is added):

| Scenario | Oracle | Replay / portability |
|---|---|---|
| `column_privileges_w_result_columns` | ABI 1 | no replay (reference-derived ABI) |
| `column_privileges_w_rows` | ABI 2 | no replay |
| `column_privileges_w_matches_ansi` | ABI 3 | no replay |
| `column_privileges_w_catalog_literal` | ABI 4 | no replay |
| `column_privileges_w_schema_literal` | ABI 5 | no replay |
| `column_privileges_w_table_literal` | ABI 6 | no replay |
| `column_privileges_w_column_pattern` | ABI 7 | no replay |
| `column_privileges_w_length_counts_wchar_units` | ABI 8 | no replay |
| `column_privileges_w_required_table_name` | ABI 9 | no replay |
| `column_privileges_w_null_vs_empty` | ABI 10 | no replay |
| `column_privileges_w_negative_name_length` | ABI 11 | no replay |
| `column_privileges_w_null_pointer_ignores_length` | ABI 12 | no replay |
| `column_privileges_w_cursor_state_precedes_arguments` | ABI 13 | no replay |
| `column_privileges_w_clears_prepared_state` | ABI 14 | no replay |
| `column_privileges_w_forwards_get_column_privileges` | ABI 15 | no replay |
| `column_privileges_w_sidecar_rejection` | ABI 16 | no replay |
| `column_privileges_w_transport_failure` | ABI 17 | no replay |
| `column_privileges_w_get_functions_id` | ABI 18 | no replay |
| `column_privileges_w_invalid_handles` | ABI 19 | no replay (dm reference-only) |
| `column_privileges_w_export_surface` | `exports_all_entrypoints` | no replay |

## Shared-file updates (coder)

Numbers recomputed from the tree on this branch; do not copy them from the
brief.

- `sdk/abi-tests/exported-symbols.txt`: add `"SQLColumnPrivilegesW"` after
  `"SQLColumnPrivileges"`. `sdk/abi-tests/tests/export_table.rs` compares the
  actual DLL export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` then covers the
  symbol. Add
  `ColumnPrivilegesWFn` (beside `ColumnPrivilegesFn`, line 298), the
  `SQL_API_SQLCOLUMNPRIVILEGES` (56) constant, and
  `column_privileges_w_through_the_dll`.
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/developer/conformance-matrix.md`: title "the 81 exports" -> "the 82 exports"
  (line 1); add a `SQLColumnPrivilegesW` row after `SQLColumnPrivileges`
  (line 93) with UTF-16LE filters, `SQLWCHAR`-counted `NameLength1..4`, the
  required `TableName` (null `HY009`) and its literal catalog/schema/table plus
  pattern column, a null optional pointer as the unconstrained filter with its
  length ignored and `""` matching only the empty name, a negative length other
  than `SQL_NTS` on a non-null pointer as `HY090`, the open-cursor `24000` gate
  before the filter reads and the required-name check, the identical eight-column
  result set, and the inherited `HYT00`/`HY000`/`08S01` mapping; reference-derived,
  ABI `column_privileges_w_through_the_dll`. Extend the no-capture note
  (lines 134-143) from twenty-eight to twenty-nine wide entrypoints and name
  `SQLColumnPrivilegesW`; add it to the `SQLWCHAR`-unit list (lines 151-154).
- `docs/handoff.md`: "81 exports" -> 82 (line 29); add
  `SQLColumnPrivilegesW` to the surface list (line 33) and to the wide lists
  (lines 37-45); change "twenty-eight Phase 5 wide entrypoints" to twenty-nine
  (line 40); remove `SQLColumnPrivilegesW` from the remaining W-list wording
  (lines 45-46 and 56-57), leaving `SQLSetDescRec` as the only non-wide note
  (no reference W page, no `odbc32.dll` export). The replay counts are
  unchanged.
- `DEVELOPMENT.md`: "the 81 exports" -> 82 (line 213); the ABI test row `57`
  -> `58` (line 181); add `SQLColumnPrivilegesW` to the `ffi/statement.rs`
  export list (line 83).
- `docs/archive/roadmap.md`: Phase 5 ledger line (line 746) — add
  `SQLColumnPrivilegesW` to the landed wide list and state that the reference
  W-list is complete; the only non-wide note is `SQLSetDescRec` (no reference W
  page, no export).
- `sdk/src/odbc/ffi/mod.rs`: add `SQLColumnPrivilegesW` to the `statement`
  re-export list (line 37).
- `sdk/src/odbc/functions.rs`: **no change.** `SQL_API_SQLCOLUMNPRIVILEGES`
  (56) covers both symbols and is already `true` (line 119).
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 55)`. Update the comment (lines 155-159) to "82
  exported symbols over 53 supported ids (the twenty-nine W symbols share ids
  6, 7, 8, 11, 17, 19, 21, 40, 41, 45, 47, 53, 54, 56, 60, 62, 65, 66, 67,
  70, 1007, 1008, 1009, 1010, 1011, 1014, 1016, 1017, and 1020)".
- `sdk/src/odbc/ffi/statement.rs`: add `SQLColumnPrivilegesW` beside the ANSI
  entrypoint under `guard_with_handle` + the same
  handle/connection/cursor/filter order. Prefer factoring the shared flow out
  of `column_privileges` the way `tables(...)` serves both forms, with a `wide`
  flag selecting `read_wide_filter`. Keep the required-`TableName` check after
  the catalog/schema reads and before reading the table length. Reuse
  `handles::ColumnPrivilegeFilters`, the existing `get_column_privileges`
  request (field 34), `begin_catalog_call`, and `install_catalog_result`. No
  protocol change.
- The mock and the CSV samples: **no change.** They already answer
  `get_column_privileges` and expose the sample column-privilege catalog; the
  width is a host-boundary concern only.
- `.claude/rules/odbc-behavior.md` and `.claude/rules/wire-protocol.md`:
  **architect-owned.** The rules are already stale after the ANSI slice
  (`docs/archive/deferred.md`, 2026-12-06, open). When permitted, add the
  `SQLColumnPrivileges` bullet and the `SQLColumnPrivilegesW` wide-count/list
  entry, and add `get_column_privileges = 34` to the wire-protocol envelope
  list.

## Conflicts / pending

- **No SQL Server capture exists** for `SQLColumnPrivilegesW`; the ANSI
  `sql_column_privileges_*` captures and the direct-FFI ABI test are the only
  oracle. The SQL Server ANSI driver exports no W entrypoint and CI has no SQL
  Server, so no capture is possible for the wide form; the capture-based replay
  set is unchanged.
- **No reference/capture conflict.** The required `TableName` (`HY009`), the
  literal catalog/schema/table and pattern column, the negative-length `HY090`,
  the open-cursor `24000`, and the eight result columns agree between the
  reference and the ANSI capture. The wide form inherits them.
- **The function page is silent on the null-pointer rule for the three optional
  names.** The Arguments section states only the empty-string, literal/pattern,
  and metadata-id rules; the landed ANSI host (`read_filter`) defines a null
  pointer as the unconstrained filter. The wide form mirrors ANSI; this is a
  documented reference gap, not a capture conflict.
- **`HY009` in this wide fixture is the required `TableName` only.** The
  fixture never sets `SQL_ATTR_METADATA_ID`, so the effective default
  `SQL_FALSE` applies; the metadata-id clauses are reference-derived phase-5
  scenarios with no capture (the attribute is implemented, not rejected).
- **`HY090` is DM-produced but the host produces it in the direct-FFI test.**
  The reference marks "(DM)"; the direct-FFI wide test calls the DLL, so the
  host returns the same `SQL_ERROR`/`HY090` (the same producer difference the
  ANSI captures already document). This is not a behavior conflict.
- **The catalog's literal-versus-pattern distinction cannot be positively
  staged.** The mock models the sample catalog as NULL, so every non-null
  `CatalogName` (literal or `%`) yields zero rows. The schema/table literal and
  column pattern steps prove those paths; the literal catalog is
  reference-derived.
- **`TableName` is required and literal, so the widest result is one table.**
  The mock has two tables and no way to select both through this entrypoint;
  the 28-row `customers` set is the unfiltered maximum. This matches the
  reference (a null table is `HY009`, a `%` table is literal).
- **Schema and table matching are backend-owned.** The mock uses `literal_matches`
  for the schema and table and `like` for the column, so `d%`/`custom%` match
  nothing and `cust%`/`ratin_` match; the reference's "`""` denotes tables
  without a schema" is not positively staged (the sample tables have a schema),
  matching the `SQLTablePrivilegesW`/`SQLColumnsW` precedent.
- **The mock cannot echo catalog filter arguments.** `MOCK_SIDECAR_REPORT` logs
  only `request get_column_privileges`, so no ABI step asserts the forwarded
  string bytes. The pattern, empty/null, catalog, and unit-count steps prove the
  decoded filters reached the backend through their result sets.
- **Non-ASCII filters cannot be positively staged.** The sample table and column
  names are ASCII, so a non-ASCII filter yields an empty result and cannot prove
  exact code-point round-tripping. The ABI test asserts ASCII text and unit
  counts; the UTF-16 decode itself is covered by
  `strings.rs::wide_non_ascii_round_trips`.
- **SQL Server's captured result set uses wide character columns.** The ANSI
  capture returns the six name columns as `SQL_WVARCHAR` where the reference says
  `Varchar`; the mock uses the same character family (the
  `SQLTablePrivileges` precedent). The reference permits driver-defined
  metadata, so this is not a capture/reference conflict.
- **A malformed but successful catalog reply is still `HY000`-deferred**
  (`docs/archive/deferred.md`, 2026-12-03, open). There is no mock mode for it; the wide
  form inherits the ANSI gap and is not tested for it here.
- **The `HY090` "maximum length exceeded" row is unreachable** through
  `SQLSMALLINT` lengths (resolved decision 2) and is not tested.
- **Captured rows are not portable.** SQL Server returns its own catalog,
  schema (`dbo`/`sys`), grantor/grantee, privilege names, `IS_GRANTABLE`, and
  system-object rows. The ABI test pins only the mock's sample catalog rows; no
  capture value is matched.
- **The `.claude/rules` catalog-function lists are stale** after ANSI
  `SQLColumnPrivileges` (`docs/archive/deferred.md`, 2026-12-06, open). The rule files
  are architect-owned; this spec records the needed update instead of editing
  them.
