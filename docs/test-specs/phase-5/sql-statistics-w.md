# SQLStatisticsW (Phase 5)

## Reference

- [SQLStatistics function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlstatistics-function?view=sql-server-ver17)
  (fetched 2026-12-06; source of the digest: the Summary, the Syntax block,
  all nine argument paragraphs including the required-`TableName` sentence,
  the Returns line, the complete Diagnostics/SQLSTATE table, and the Comments
  on the ordering, the 13-column result set, and the `SQL_TABLE_STAT` rule)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  (fetched 2026-12-06; states count-of-characters vs count-of-bytes, defines
  count-of-characters as WCHAR (16-bit words) for Unicode functions, and lists
  `SQLStatistics` among the functions with ANSI and W versions)
- Windows SDK `um/sql.h` (10.0.26100.0) for `SQLWCHAR`, `SQLSMALLINT`,
  `SQLUSMALLINT`, `SQLRETURN`, and `SQL_NTS`; `um/sqlext.h` for the catalog
  SQLSTATEs and the `SQL_INDEX_UNIQUE` (0), `SQL_INDEX_ALL` (1),
  `SQL_QUICK` (0), and `SQL_ENSURE` (1) constants.

This is a **reference-derived spec**. There is no SQL Server capture for the
wide entrypoint: the SQL Server ANSI driver exports no W entrypoint, CI has no
SQL Server, and `SQLStatistics` is a sidecar-backed catalog function whose
captured rows are SQL-Server-specific. No `ScenarioDefinition` is added and
`test-data/expected/function-baselines.json`, `REQUIRED_SCENARIOS`, and
`test-data/expected/*` are unchanged. The precedents are
`docs/test-specs/phase-5/sql-statistics.md` (the landed ANSI behavior this form
mirrors), `docs/test-specs/phase-5/sql-primary-keys-w.md` and
`sql-foreign-keys-w.md` (the closest wide catalog entrypoints and the spec
shape), and `docs/test-specs/phase-5/sql-tables-w.md` (`read_wide_filter`,
`SQLWCHAR`-counted `NameLength`, null vs empty, the open-cursor gate). The test
of record is the direct-FFI ABI test `statistics_w_through_the_dll`; the
capture-based replay set is unchanged.

The target is `SQLStatisticsW` only (D18). The ANSI `SQLStatistics` is landed on
`main` (PR #139, commit `32436e5`; `sdk/src/odbc/ffi/statement.rs`, shared body
at line 2575, export at line 2716) and is the behavioral template: it validates
the handle and connection, runs the open-cursor gate, reads the three literal
filters, rejects a null `TableName` with `HY009`, forwards the filters and the
`Unique`/`Reserved` options in a `get_statistics` request, and installs the
reply's 13-column `Result` and first `Page`. The wide form changes only the
boundary: the three name pointers are `SQLWCHAR *` (UTF-16LE) and
`NameLength1..3` count `SQLWCHAR` (16-bit) units. `Unique` and `Reserved` stay
`SQLUSMALLINT` numerics. No protocol frame is added and the sidecar is unaware
of the width.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Summary

`SQLStatistics` retrieves a list of statistics about a single table and the indexes associated with the table. The driver returns the information as a result set.

### Syntax

```cpp
SQLRETURN SQLStatistics(
     SQLHSTMT        StatementHandle ,
     SQLCHAR *       CatalogName ,
     SQLSMALLINT     NameLength1 ,
     SQLCHAR *       SchemaName ,
     SQLSMALLINT     NameLength2 ,
     SQLCHAR *       TableName ,
     SQLSMALLINT     NameLength3 ,
     SQLUSMALLINT    Unique ,
     SQLUSMALLINT    Reserved);
```

The wide form `SQLStatisticsW` substitutes `SQLWCHAR *` for each of the three
name pointers; the three `NameLength` arguments stay `SQLSMALLINT` and count
`SQLWCHAR` units (see "Unicode argument units"). `Unique` and `Reserved` stay
`SQLUSMALLINT`.

### Arguments

#### *StatementHandle*

[Input] Statement handle.

#### *CatalogName*

[Input] Catalog name. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, an empty string (`""`) indicates those tables that don't have catalogs. *CatalogName* can't contain a string search pattern.

If the `SQL_ATTR_METADATA_ID` statement attribute is set to `SQL_TRUE`, *CatalogName* is treated as an identifier and its case isn't significant. If it's `SQL_FALSE`, *CatalogName* is an ordinary argument; it's treated literally, and its case is significant. For more information, see [Arguments in Catalog Functions](../develop-app/arguments-in-catalog-functions).

#### *NameLength1*

[Input] Length in characters of *CatalogName*.

#### *SchemaName*

[Input] Schema name. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, an empty string (`""`) indicates those tables that don't have schemas. *SchemaName* can't contain a string search pattern.

If the `SQL_ATTR_METADATA_ID` statement attribute is set to `SQL_TRUE`, *SchemaName* is treated as an identifier and its case isn't significant. If it's `SQL_FALSE`, *SchemaName* is an ordinary argument; it's treated literally, and its case is significant.

#### *NameLength2*

[Input] Length in characters of *SchemaName*.

#### *TableName*

[Input] Table name. This argument can't be a null pointer. *TableName* can't contain a string search pattern.

If the `SQL_ATTR_METADATA_ID` statement attribute is set to `SQL_TRUE`, *TableName* is treated as an identifier and its case isn't significant. If it's `SQL_FALSE`, *TableName* is an ordinary argument; it's treated literally, and its case is significant.

#### *NameLength3*

[Input] Length in characters of *TableName*.

#### *Unique*

[Input] Type of index: `SQL_INDEX_UNIQUE` or `SQL_INDEX_ALL`.

#### *Reserved*

[Input] Indicates the importance of the `CARDINALITY` and `PAGES` columns in the result set. The following options affect the return of the `CARDINALITY` and `PAGES` columns only; index information is returned even if `CARDINALITY` and `PAGES` aren't returned.

`SQL_ENSURE` requests that the driver unconditionally retrieves the statistics. (Drivers that conform only to the Open Group standard and don't support ODBC extensions won't be able to support `SQL_ENSURE`.)

`SQL_QUICK` requests that the driver retrieves the `CARDINALITY` and `PAGES` only if they're readily available from the server. In this case, the driver doesn't ensure that the values are current. (Applications that are written to the Open Group standard will always get `SQL_QUICK` behavior from ODBC *3.x*-compliant drivers.)

### Returns

`SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_STILL_EXECUTING`, `SQL_ERROR`, or `SQL_INVALID_HANDLE`.

### SQLSTATE (Diagnostics)

When `SQLStatistics` returns `SQL_ERROR` or `SQL_SUCCESS_WITH_INFO`, an associated `SQLSTATE` value can be obtained by calling `SQLGetDiagRec` with a *HandleType* of `SQL_HANDLE_STMT` and a *Handle* of *StatementHandle*. The following table lists the `SQLSTATE` values typically returned by `SQLStatistics` and explains each one in the context of this function; the notation `(DM)` precedes the descriptions of each `SQLSTATE` returned by the Driver Manager. The return code associated with each `SQLSTATE` value is `SQL_ERROR`, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| `01000` | General warning | Driver-specific informational message. (Function returns `SQL_SUCCESS_WITH_INFO`.) |
| `08S01` | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| `24000` | Invalid cursor state | A cursor was open on the *StatementHandle*, and `SQLFetch` or `SQLFetchScroll` had been called. This error is returned by the Driver Manager if `SQLFetch` or `SQLFetchScroll` hasn't returned `SQL_NO_DATA` and is returned by the driver if `SQLFetch` or `SQLFetchScroll` has returned `SQL_NO_DATA`.A cursor was open on the *StatementHandle*, but `SQLFetch` or `SQLFetchScroll` hadn't been called. |
| `40001` | Serialization failure | The transaction was rolled back because of a resource deadlock with another transaction. |
| `40003` | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction can't be determined. |
| `HY000` | General error | An error occurred for which there was no specific `SQLSTATE` and for which no implementation-specific `SQLSTATE` was defined. The error message returned by `SQLGetDiagRec` in the *\*MessageText* buffer describes the error and its cause. |
| `HY001` | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| `HY008` | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, `SQLCancel` or `SQLCancelHandle` was called on the *StatementHandle*, and then the function was called again on the *StatementHandle*.The function was called, and before it completed execution, `SQLCancel` or `SQLCancelHandle` was called on the *StatementHandle* from a different thread in a multithread application. |
| `HY009` | Invalid use of null pointer | The *TableName* argument was a null pointer.The `SQL_ATTR_METADATA_ID` statement attribute was set to `SQL_TRUE`, the *CatalogName* argument was a null pointer, and the `SQL_CATALOG_NAME`*InfoType* returns that catalog names are supported.(DM) The `SQL_ATTR_METADATA_ID` statement attribute was set to `SQL_TRUE`, and the *SchemaName* argument was a null pointer. |
| `HY010` | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the `SQLStatistics` function was called.(DM) `SQLExecute`, `SQLExecDirect`, or `SQLMoreResults` was called for the *StatementHandle* and returned `SQL_PARAM_DATA_AVAILABLE`. This function was called before data was retrieved for all streamed parameters.(DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called.(DM) `SQLExecute`, `SQLExecDirect`, `SQLBulkOperations`, or `SQLSetPos` was called for the *StatementHandle* and returned `SQL_NEED_DATA`. This function was called before data was sent for all data-at-execution parameters or columns. |
| `HY013` | Memory management error | The function call couldn't be processed because the underlying memory objects couldn't be accessed, possibly because of low memory conditions. |
| `HY090` | Invalid string or buffer length | (DM) The value of one of the name length arguments was less than 0 but not equal to `SQL_NTS`.The value of one of the name length arguments exceeded the maximum length value for the corresponding name. |
| `HY100` | Uniqueness option type out of range | (DM) An invalid *Unique* value was specified. |
| `HY101` | Accuracy option type out of range | (DM) An invalid *Reserved* value was specified. |
| `HY117` | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| `HYC00` | Optional feature not implemented | A catalog was specified, and the driver or data source doesn't support catalogs.A schema was specified and the driver or data source doesn't support schemas.The combination of the current settings of the `SQL_ATTR_CONCURRENCY` and `SQL_ATTR_CURSOR_TYPE` statement attributes wasn't supported by the driver or data source.The `SQL_ATTR_USE_BOOKMARKS` statement attribute was set to `SQL_UB_VARIABLE`, and the `SQL_ATTR_CURSOR_TYPE` statement attribute was set to a cursor type for which the driver doesn't support bookmarks. |
| `HYT00` | Timeout expired | The query timeout period expired before the data source returned the requested result set. The timeout period is set through `SQLSetStmtAttr`, `SQL_ATTR_QUERY_TIMEOUT`. |
| `HYT01` | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through `SQLSetConnectAttr`, `SQL_ATTR_CONNECTION_TIMEOUT`. |
| `IM001` | Driver doesn't support this function | (DM) The driver associated with the *StatementHandle* doesn't support the function. |
| `IM017` | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| `IM018` | `SQLCompleteAsync` hasn't been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns `SQL_STILL_EXECUTING` and if notification mode is enabled, `SQLCompleteAsync` must be called on the handle to do post-processing and complete the operation. |

### Comments (arguments and result set)

`SQLStatistics` returns information about a single table as a standard result set, ordered by `NON_UNIQUE`, `TYPE`, `INDEX_QUALIFIER`, `INDEX_NAME`, and `ORDINAL_POSITION`. The result set combines statistics information (in the `CARDINALITY` and `PAGES` columns of the result set) for the table with information about each index. For information about how this information might be used, see [Uses of Catalog Data](../develop-app/uses-of-catalog-data).

To determine the actual lengths of the `TABLE_CAT`, `TABLE_SCHEM`, `TABLE_NAME`, and `COLUMN_NAME` columns, an application can call `SQLGetInfo` with the `SQL_MAX_CATALOG_NAME_LEN`, `SQL_MAX_SCHEMA_NAME_LEN`, `SQL_MAX_TABLE_NAME_LEN`, and `SQL_MAX_COLUMN_NAME_LEN` options.

Note

For more information about the general use, arguments, and returned data of ODBC catalog functions, see [Catalog Functions](../develop-app/catalog-functions).

The following columns have been renamed for ODBC *3.x*. The column name changes don't affect backward compatibility because applications bind by column number.

| ODBC 2.0 column | ODBC*3.x*column |
| --- | --- |
| `TABLE_QUALIFIER` | `TABLE_CAT` |
| `TABLE_OWNER` | `TABLE_SCHEM` |
| `SEQ_IN_INDEX` | `ORDINAL_POSITION` |
| `COLLATION` | `ASC_OR_DESC` |

The following table lists the columns in the result set. Additional columns beyond column 13 (`FILTER_CONDITION`) can be defined by the driver. An application should gain access to driver-specific columns by counting down from the end of the result set instead of specifying an explicit ordinal position. For more information, see [Data Returned by Catalog Functions](../develop-app/data-returned-by-catalog-functions).

| Column name | Column number | Data type | Comments |
| --- | --- | --- | --- |
| `TABLE_CAT` (ODBC 1.0) | 1 | **varchar** | Catalog name of the table to which the statistic or index applies; `NULL` if not applicable to the data source. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string (`""`) for those tables that don't have catalogs. |
| `TABLE_SCHEM` (ODBC 1.0) | 2 | **varchar** | Schema name of the table to which the statistic or index applies; `NULL` if not applicable to the data source. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string (`""`) for those tables that don't have schemas. |
| `TABLE_NAME` (ODBC 1.0) | 3 | **varchar** not `NULL` | Table name of the table to which the statistic or index applies. |
| `NON_UNIQUE` (ODBC 1.0) | 4 | **smallint** | Indicates whether the index doesn't allow duplicate values:`SQL_TRUE` if the index values can be nonunique.`SQL_FALSE` if the index values must be unique.`NULL` is returned if `TYPE` is `SQL_TABLE_STAT`. |
| `INDEX_QUALIFIER` (ODBC 1.0) | 5 | **varchar** | The identifier that is used to qualify the index name doing a `DROP INDEX`; `NULL` is returned if an index qualifier isn't supported by the data source or if `TYPE` is `SQL_TABLE_STAT`. If a non-null value is returned in this column, it must be used to qualify the index name on a `DROP INDEX` statement; otherwise, the `TABLE_SCHEM` should be used to qualify the index name. |
| `INDEX_NAME` (ODBC 1.0) | 6 | **varchar** | Index name; `NULL` is returned if `TYPE` is `SQL_TABLE_STAT`. |
| `TYPE` (ODBC 1.0) | 7 | **smallint** not `NULL` | Type of information being returned:`SQL_TABLE_STAT` indicates a statistic for the table (in the `CARDINALITY` or `PAGES` column).`SQL_INDEX_BTREE` indicates a B-Tree index.`SQL_INDEX_CLUSTERED` indicates a clustered index.`SQL_INDEX_CONTENT` indicates a content index.`SQL_INDEX_HASHED` indicates a hashed index.`SQL_INDEX_OTHER` indicates another type of index. |
| `ORDINAL_POSITION` (ODBC 1.0) | 8 | **smallint** | Column sequence number in index (starting with 1); `NULL` is returned if `TYPE` is `SQL_TABLE_STAT`. |
| `COLUMN_NAME` (ODBC 1.0) | 9 | **varchar** | Column name. If the column is based on an expression, such as `SALARY + BENEFITS`, the expression is returned; if the expression can't be determined, an empty string is returned. `NULL` is returned if `TYPE` is `SQL_TABLE_STAT`. |
| `ASC_OR_DESC` (ODBC 1.0) | 10 | **char(1)** | Sort sequence for the column: "A" for ascending; "D" for descending; `NULL` is returned if column sort sequence isn't supported by the data source or if `TYPE` is `SQL_TABLE_STAT`. |
| `CARDINALITY` (ODBC 1.0) | 11 | **integer** | Cardinality of table or index; number of rows in table if `TYPE` is `SQL_TABLE_STAT`; number of unique values in the index if `TYPE` isn't `SQL_TABLE_STAT`; `NULL` is returned if the value isn't available from the data source. |
| `PAGES` (ODBC 1.0) | 12 | **integer** | Number of pages used to store the index or table; number of pages for the table if `TYPE` is `SQL_TABLE_STAT`; number of pages for the index if `TYPE` isn't `SQL_TABLE_STAT`; `NULL` is returned if the value isn't available from the data source or if not applicable to the data source. |
| `FILTER_CONDITION` (ODBC 2.0) | 13 | **varchar** | If the index is a filtered index, this is the filter condition, such as `SALARY > 30000`; if the filter condition can't be determined, this is an empty string.`NULL` if the index isn't a filtered index, it can't be determined whether the index is a filtered index, or `TYPE` is `SQL_TABLE_STAT`. |

If the row in the result set corresponds to a table, the driver sets `TYPE` to `SQL_TABLE_STAT` and sets `NON_UNIQUE`, `INDEX_QUALIFIER`, `INDEX_NAME`, `ORDINAL_POSITION`, `COLUMN_NAME`, and `ASC_OR_DESC` to `NULL`. If `CARDINALITY` or `PAGES` aren't available from the data source, the driver sets them to `NULL`.

### Argument rules (from Arguments and Comments)

- **All three names are literal values, not search patterns.** `CatalogName`,
  `SchemaName`, and `TableName` each "can't contain a string search pattern."
  `%` and `_` match themselves.
- **`TableName` is required.** "This argument can't be a null pointer." The
  reference's `HY009` row: "The *TableName* argument was a null pointer."
- **Empty string for catalog/schema.** "an empty string (`""`) indicates those
  tables that don't have catalogs" (`CatalogName`), and the analogous sentence
  for `SchemaName`.
- **`SQL_ATTR_METADATA_ID` is implemented** at statement and connection scope
  (phase 5; `docs/test-specs/phase-5/sql-attributes.md`), default `SQL_FALSE`.
  "If it's `SQL_FALSE`, *CatalogName* is an ordinary argument; it's treated
  literally, and its case is significant" (the same for
  `SchemaName`/`TableName`); under `SQL_TRUE` all three are identifiers.
- **`Unique` and `Reserved`.** `Unique` is `SQL_INDEX_UNIQUE` or
  `SQL_INDEX_ALL`; an invalid value is `HY100` (DM). `Reserved` is `SQL_QUICK`
  or `SQL_ENSURE`; an invalid value is `HY101` (DM). The options affect only
  `CARDINALITY`/`PAGES`; index information is returned even when they aren't.
- **Result-set order.** "ordered by `NON_UNIQUE`, `TYPE`, `INDEX_QUALIFIER`,
  `INDEX_NAME`, and `ORDINAL_POSITION`."
- **Result columns.** "Additional columns beyond column 13 (`FILTER_CONDITION`)
  can be defined by the driver." The 13 columns are `TABLE_CAT`,
  `TABLE_SCHEM`, `TABLE_NAME`, `NON_UNIQUE`, `INDEX_QUALIFIER`, `INDEX_NAME`,
  `TYPE`, `ORDINAL_POSITION`, `COLUMN_NAME`, `ASC_OR_DESC`, `CARDINALITY`,
  `PAGES`, `FILTER_CONDITION`, in that order.
- **Table-statistic rows.** "If the row in the result set corresponds to a
  table, the driver sets `TYPE` to `SQL_TABLE_STAT` and sets `NON_UNIQUE`,
  `INDEX_QUALIFIER`, `INDEX_NAME`, `ORDINAL_POSITION`, `COLUMN_NAME`, and
  `ASC_OR_DESC` to `NULL`."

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

`SQLStatistics` is in that page's list of functions that support both Unicode
(W) and ANSI (A) versions: "**... SQLSpecialColumns** **SQLStatistics**
**SQLTablePrivileges** **SQLTables**".

## Resolved decisions

These decisions are reference-derived (there is no capture for the wide
entrypoint) and follow the landed ANSI behavior unless the boundary differs.

### 1. `NameLength1..3` count `SQLWCHAR` units (16-bit words), not bytes

The function page defines each as "Length in characters of
*CatalogName*/...". The Unicode page says that for "Unicode functions that
always return or take strings or length arguments, the arguments are passed as
count-of-characters", and that "Count-of-characters refers to ... the number of
WCHAR (16-bit words) for UNICODE functions." `SQLStatisticsW` takes only
string/length arguments and numeric options (no server length information and
no opaque transfer-size argument), so it is not the `SQLGetInfoW`
count-of-bytes exception. Therefore:

- Each `NameLengthN` is the `SQLWCHAR` count of the corresponding buffer,
  including or excluding the NUL as the application chooses (a positive length
  selects that many units; `SQL_NTS` scans to the NUL).
- A non-BMP character is a surrogate pair and counts as two units.
- The ANSI form counts bytes in the active code page (its `SQLCHAR` length).
- `Unique` and `Reserved` are `SQLUSMALLINT` numerics, unchanged.

Consequence for the ABI test: `TableName` `customers` with `NameLength3 == 9`
selects the two sample rows. Had the length been interpreted as bytes, only the
first four units (`cust`) would have been read (an unknown table, zero rows).
The literal `c%` probe cannot pin the unit count here (both `c` and `c%` are
literal and match nothing), so the explicit nine-unit name is the decisive
probe.

### 2. `SQL_NTS` and negative lengths

- `SQL_NTS` (-3) scans to the first NUL unit, bounded by the host's
  `MAX_STRING_UNITS` (524,288 units).
- Any other negative length is `SQL_ERROR`/`HY090` ("(DM) The value of one of
  the name length arguments was less than 0 but not equal to `SQL_NTS`"), for a
  non-null name pointer. The wide form reuses
  `statement.rs::read_wide_filter` -> `strings.rs::read_wide_string`, mirroring
  the ANSI host's `read_filter` path.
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

`TableName` is the exception: the reference says it "can't be a null pointer",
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

Semantics in the mock sample catalog: `customers` and `orders` each have a
table statistic and one unique primary-key index, with NULL catalog/schema.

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
the schema read and the table read: catalog, schema, `TableName` null, table.
`Unique` and `Reserved` are numeric and are not validated by the host. All
length failures post the same `HY090`, so the relative order among the three
length checks is **not observable**; what is observable is:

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
  bad length or a null table sends no `get_statistics` frame.
- A null catalog/schema suppresses its own length error; a bad length on a
  non-null argument still yields `HY090`.

### 5. `HY009`: the required `TableName` and the `SQL_TRUE` identifier clauses

`HY009` is **produced by this host** for a null `TableName`, matching the
reference's "The *TableName* argument was a null pointer" row and the ANSI
capture (`sql_statistics_all`, `sql_statistics_null_vs_empty`).
`SQL_ATTR_METADATA_ID` is implemented at statement and connection scope (phase
5; the sidecar resolves statement setting, else connection setting, else
`SQL_FALSE`), so under effective `SQL_TRUE` all three names are identifiers and
a null `CatalogName`/`SchemaName` is also `HY009` (`CatalogName` included
because `SQL_CATALOG_NAME` returns `"Y"`). Those paths are reference-derived
phase-5 scenarios (`statistics_metadata_id_true_*`,
`wide_metadata_id_true_identifier_semantics`); this wide fixture keeps the
captured `SQL_FALSE` default, and the wide form mirrors ANSI.

The phase-5 capture classified `HY009` as `flex/dm` because the SQL Server
Driver Manager screened the null table before the driver; the direct-FFI wide
test calls the DLL and the host itself returns the same `SQL_ERROR`/`HY009`.
This is the same producer difference documented for `HY090` in the ANSI
capture, not a behavior conflict.

### 6. Cursor state: an open cursor is `24000`, before any state change

The ANSI host checks `handles::lock(&stmt.result).is_some()` after clearing
diagnostics and before reading the filters or the required table. The
reference's `24000` row covers both "`SQLFetch` was called" and "`SQLFetch` had
not been called"; the host reports `24000` for any open cursor. The open cursor
is not replaced or closed. The wide form must apply the same check at the same
point.

### 7. `SQLDisconnect` leaves a disconnected statement, not `08003`

`SQLDisconnect` invalidates the connection's live statement handles (D1), so a
call on a previously live statement is `SQL_INVALID_HANDLE`, never `08003`.
`08003` is not produced by `SQLStatistics` in any reachable state (a statement
cannot be allocated without an open connection). The wide form inherits this.

### 8. Result-set handling and truncation are unchanged

`SQLStatisticsW` writes no application buffer. A successful call installs the
sidecar reply's 13-column `Result` and first `Page` through the same
`install_catalog_result` path as ANSI, so `SQLNumResultCols`, `SQLFetch`,
`SQLGetData`, `SQLBindCol`, `SQLDescribeCol`, `SQLColAttribute`, and
`SQLRowCount` read it exactly as they do after ANSI `SQLStatistics`. The mock's
metadata (the reference shape) keeps the six name columns `SQL_WVARCHAR(128)`,
`NON_UNIQUE`/`TYPE`/`ORDINAL_POSITION` `SQL_SMALLINT`, `ASC_OR_DESC`
`SQL_CHAR(1)`, `CARDINALITY`/`PAGES` `SQL_INTEGER`, and `FILTER_CONDITION`
`SQL_VARCHAR(128)`. Truncation is a `SQLGetData`/`SQLBindCol` concern, not a
`SQLStatisticsW` concern; no `01004` is posted by this function. Later pages are
fetched through the existing `fetch` request keyed by
`(connection_id, statement_id)`.

### 9. Sidecar mapping is inherited unchanged

- A sidecar rejection is mapped from the operation reply's `sql_state` (empty ->
  `HY000`); the mock's `statistics-fail` mode mirrors the other catalog
  failures.
- An unexpected response (not an `Operation`) is `HY000`.
- A transport failure is `08S01` and shuts the sidecar down.
- A successful reply installs the catalog result; a failure leaves the statement
  idle (`begin_catalog_call` already cleared the query, prepared state, result,
  and IRD before the request).
- `get_env` failing (environment token missing) is `08001`; this is a defensive
  path and is not staged.

### 10. `SQLGetFunctions` id

`SQL_API_SQLSTATISTICS` is **53** (`sdk/src/odbc/functions.rs`, line 116) and
is already `true`. The wide symbol shares id 53 with the ANSI symbol, exactly as
the other wide symbols share their ANSI ids. The supported bitmap and the
individual answers do not change; only the export count and the wide-id comment
in `test-harness/tests/connection_get_functions.rs` need updating.

### 11. `Unique`/`Reserved` are forwarded verbatim; `HY100`/`HY101` are DM-only

The ANSI host does not validate `Unique` or `Reserved`; it forwards them
verbatim in `StatisticsFilters` and the backend decides. The reference marks
`HY100`/`HY101` (DM), and the direct-FFI path has no Driver Manager to produce
them, so an out-of-range `Unique`/`Reserved` is not rejected by this host (the
mock still returns a successful result). The wide form mirrors ANSI: it
validates no numeric option and adds no new `HY100`/`HY101` path. This is an
inherited ANSI gap, recorded in "Conflicts / pending", not a capture conflict.

## Host behavior contract

`SQLStatisticsW` mirrors ANSI `SQLStatistics`; only the three name pointers and
their lengths change. Validation and call order, checked in this order:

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
9. **Request.** Send `GetStatisticsRequest { connection_id, statement_id,
   catalog, schema, table, unique, reserved, max_rows: PAGE_SIZE }` through the
   existing `get_statistics` frame; on success install `Result`/first `Page`
   (`install_catalog_result`); map a failure as in resolved decision 9.

The wide form forwards the decoded UTF-16 filters to the same UTF-8 protobuf
fields the ANSI form fills (`catalog`/`schema` optional, `table` required) and
the same `unique`/`reserved` numerics, so the backend's literal-value semantics
and the mock's `filtered_statistics` are unchanged.

### SQLSTATEs this slice can produce

- **Produced by `SQLStatisticsW`:** `HY090` (a non-null name pointer with a
  negative length other than `SQL_NTS`), `HY009` (a null `TableName`), `24000`
  (open cursor), and the inherited sidecar states `HY000`, `08S01` (plus a
  backend-supplied state such as `HYT00` in the `statistics-fail` mock mode).
- **Return code only:** `SQL_INVALID_HANDLE` (null, wrong-type, stale/freed, or
  disconnected statement), with no diagnostic.
- **Defensive/inherited:** `08001` from the host's environment-unavailable
  mapping.
- **Not produced:** `01000`, `01004`, `40001`, `40003`, `HY001`, `HY008`,
  `HY010`, `HY013`, `HY100`, `HY101`, `HY117`, `HYC00`, `HYT01`, `IM001`,
  `IM017`, and `IM018` — no async, cancel, suspended-transaction,
  catalog-unsupported, or numeric-option-validation path exists in this
  host-local/sidecar-backed slice, and the fixture never sets
  `SQL_ATTR_METADATA_ID` (the `SQL_TRUE` identifier path is the phase-5
  scenario, not a wide row here). `SQL_STILL_EXECUTING` (a return code, not a
  SQLSTATE) is likewise never returned.

## Scenarios

No `ScenarioDefinition` is added: the sidecar channel already exists and is
captured through ANSI `SQLStatistics` (`sql_statistics_*`), and no SQL Server
capture exists for the wide entrypoint. Each row is a host/ABI test scenario,
classified for replay. All rows are exercised in
`sdk/abi-tests/tests/catalog.rs::statistics_w_through_the_dll`.

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `statistics_w_table` | `TableName` `customers` returns the 13 reference columns and two rows: the table statistic (`TYPE` 0, `CARDINALITY` 6, `PAGES` 1) and the unique `PK_customers` index (`NON_UNIQUE` 0, `TYPE` 1, `ORDINAL_POSITION` 1, `customer_id`, `ASC_OR_DESC` `A`), row count `-1`, and clear diagnostics. | none / portable | ABI 1 |
| `statistics_w_matches_ansi` | The wide call installs the same 13 columns and the same two rows as ANSI `SQLStatistics`. | none / portable | ABI 2 |
| `statistics_w_table_orders` | `TableName` `orders` returns its table statistic (`CARDINALITY` 7) and unique `PK_orders` index. | none / portable | ABI 3 |
| `statistics_w_unique_only` | `SQL_INDEX_UNIQUE` keeps the table statistic and returns the unique index (two rows). | none / portable | ABI 4 |
| `statistics_w_reserved_ensure` | `SQL_ENSURE` returns the same two rows (`CARDINALITY`/`PAGES` present). | none / portable | ABI 5 |
| `statistics_w_length_counts_wchar_units` | `TableName` `customers` with `NameLength3` 9 selects the two rows, pinning `SQLWCHAR`-unit counting. | none / portable | ABI 6 |
| `statistics_w_literal_not_pattern` | `TableName` `c%` and `order_` match nothing, proving literal values rather than search patterns. | none / portable | ABI 7 |
| `statistics_w_no_match` | An unknown table name is a successful 13-column, zero-row result with row count 0. | none / portable | ABI 8 |
| `statistics_w_empty_string_vs_null` | A null `TableName` is `HY009`; `""` is a literal empty name (zero rows); a null catalog/schema is unconstrained. | none / portable | ABI 9 |
| `statistics_w_catalog_schema_forwarded` | Non-null catalog/schema filters (including `""`) are forwarded and match nothing in the sample; null is unconstrained. | none / portable | ABI 10 |
| `statistics_w_required_table_null` | A null `TableName` is `HY009`; the null check precedes its length read but follows the catalog/schema reads. | none / portable | ABI 11 |
| `statistics_w_negative_name_length` | Each non-null name pointer with `-5` is `HY090`, installs nothing, and sends no request. | none / portable | ABI 12 |
| `statistics_w_null_pointer_ignores_length` | A null catalog/schema with a negative length succeeds and is unconstrained; a null `TableName` with a negative length is `HY009`. | none / portable | ABI 13 |
| `statistics_w_cursor_state_precedes_length` | An open cursor is `24000` even with a null table or a negative length, and the cursor is untouched. | none / portable | ABI 14 |
| `statistics_w_clears_prepared_state` | A successful wide catalog call clears the prepared query, so the next `SQLExecute` is `HY010`. | none / portable | ABI 15 |
| `statistics_w_forwards_get_statistics` | A successful call sends one `request get_statistics` frame; a `HY090` or `HY009` call sends none. | none / portable | ABI 16 |
| `statistics_w_sidecar_rejection` | A `statistics-fail` rejection is mapped to its SQLSTATE (`HYT00`). | none / portable | ABI 17 |
| `statistics_w_transport_failure` | A dead sidecar is `08S01`. | none / portable | ABI 18 |
| `statistics_w_get_functions_id` | `SQLGetFunctions` reports id 53 supported for the ANSI/wide pair. | none / portable | ABI 19 |
| `statistics_w_invalid_handles` | Null, wrong-type, freed, and post-disconnect statements are `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates invalid handles before the driver) | ABI 20 |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change.

## Expected outcomes

The setup connects with `DSN=mock`; the mock's sample catalog has two statistics
entries: `customers` (six rows, `PK_customers` on `customer_id`) and `orders`
(seven rows, `PK_orders` on `order_id`), each a table statistic plus one unique
clustered index row, with NULL `TABLE_CAT`/`TABLE_SCHEM`. The 13 columns are
`TABLE_CAT`, `TABLE_SCHEM`, `TABLE_NAME`, `NON_UNIQUE`, `INDEX_QUALIFIER`,
`INDEX_NAME`, `TYPE`, `ORDINAL_POSITION`, `COLUMN_NAME`, `ASC_OR_DESC`,
`CARDINALITY`, `PAGES`, `FILTER_CONDITION`. Rows are read with ANSI `SQLGetData`
(`SQL_C_CHAR` for text, `SQL_C_SLONG` for the numeric columns); NULL cells
report `SQL_NULL_DATA`.

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLStatisticsW` | `TableName` `customers`, `SQL_NTS`, `SQL_INDEX_ALL`, `SQL_QUICK`; catalog/schema null | `SQL_SUCCESS` | — | 13 columns; 2 rows: table stat (cat/schem/index columns NULL, `customers`, `TYPE` 0, `CARDINALITY` 6, `PAGES` 1) then `PK_customers` (`NON_UNIQUE` 0, `TYPE` 1, `ORDINAL_POSITION` 1, `customer_id`, `ASC_OR_DESC` `A`, `CARDINALITY` 6, `PAGES` 1); row count `-1`; no diagnostic |
| `SQLStatistics` (ANSI) | the same filters | `SQL_SUCCESS` | — | identical 13 columns and two rows |
| `SQLStatisticsW` | `TableName` `orders`, `SQL_NTS` | `SQL_SUCCESS` | — | 2 rows: table stat (`CARDINALITY` 7) and `PK_orders` (`order_id`) |
| `SQLStatisticsW` | `TableName` `customers`, `SQL_INDEX_UNIQUE` | `SQL_SUCCESS` | — | 2 rows (table stat and the unique index) |
| `SQLStatisticsW` | `TableName` `customers`, `SQL_ENSURE` | `SQL_SUCCESS` | — | 2 rows with `CARDINALITY`/`PAGES` |
| `SQLStatisticsW` | `TableName` `customers`, `NameLength3` 9 | `SQL_SUCCESS` | — | 2 rows (WCHAR units; a byte reading would read `cust`, zero rows) |
| `SQLStatisticsW` | `TableName` `c%`, `SQL_NTS` | `SQL_SUCCESS` | — | 13 columns; no rows; row count 0 (literal; a pattern reading would match `customers`) |
| `SQLStatisticsW` | `TableName` `order_`, `SQL_NTS` | `SQL_SUCCESS` | — | no rows (literal `_`; a pattern reading would match `orders`) |
| `SQLStatisticsW` | `TableName` `no_such_table_xyz`, `SQL_NTS` | `SQL_SUCCESS` | — | 13 columns; no rows; row count 0 |
| `SQLStatisticsW` | `TableName` `""`, length 0 or `SQL_NTS` | `SQL_SUCCESS` | — | no rows |
| `SQLStatisticsW` | `TableName` null, catalog/schema null | `SQL_ERROR` | `HY009` | nothing installed; no `get_statistics` frame |
| `SQLStatisticsW` | `TableName` null, `NameLength3` -5 | `SQL_ERROR` | `HY009` | the null check precedes its length read |
| `SQLStatisticsW` | `CatalogName` `"x"` with `-5`, `TableName` null | `SQL_ERROR` | `HY090` | the catalog read precedes the required-table check |
| `SQLStatisticsW` | each non-null name pointer with `-5` | `SQL_ERROR` | `HY090` | nothing installed; no `get_statistics` frame |
| `SQLStatisticsW` | catalog/schema null with `-5`, `TableName` `customers` `SQL_NTS` | `SQL_SUCCESS` | — | 2 rows (null ignores length) |
| `SQLStatisticsW` | `CatalogName` `""` or `SchemaName` `""` (or `flex_odbc_test`/`dbo`) | `SQL_SUCCESS` | — | no rows (the sample has no catalog/schema) |
| `SQLStatisticsW` | open cursor, `TableName` null | `SQL_ERROR` | `24000` | open cursor untouched (gate precedes `HY009`) |
| `SQLStatisticsW` | open cursor, `NameLength3` -5 | `SQL_ERROR` | `24000` | open cursor untouched (gate precedes `HY090`) |
| `SQLStatisticsW` | after `SQLPrepare`, `TableName` `customers` | `SQL_SUCCESS` | — | catalog installed; prepared state cleared |
| `SQLExecute` | after the catalog call and `SQLCloseCursor` | `SQL_ERROR` | `HY010` | nothing executed |
| `SQLStatisticsW` | `statistics-fail`, state `HYT00` | `SQL_ERROR` | `HYT00` | mapped from the operation reply |
| `SQLStatisticsW` | `die-after-connect` | `SQL_ERROR` | `08S01` | sidecar shut down |
| `SQLGetFunctions` | id 53 | `SQL_SUCCESS` | — | `SQL_TRUE` |
| `SQLStatisticsW` | null / DBC-as-STMT / freed STMT / post-disconnect | `SQL_INVALID_HANDLE` | — | no diagnostic |

## Test plan

### `sdk/abi-tests/tests/catalog.rs::statistics_w_through_the_dll`

Mirror `statistics_through_the_dll` (line 3351) and
`primary_keys_w_through_the_dll` (line 11809): the same `CONFIG_ENV_LOCK`,
temporary `driver.properties`, `mock_sidecar_path()`, `library()`, and cleanup.
Add:

- `type StatisticsWFn = unsafe extern "system" fn(SqlHandle, *mut u16, i16,
  *mut u16, i16, *mut u16, i16, u16, u16) -> SqlReturn;` and resolve
  `b"SQLStatisticsW\0"`.
- Reuse `wide(text) -> Vec<u16>` (line 974) and `diagnostic_state` (line
  986) with the existing ANSI `GetDiagRecFn`.
- Resolve the existing `AllocHandleFn`, `FreeHandleFn`, `SetEnvAttrFn`,
  `DriverConnectFn`, `DisconnectFn`, `StatisticsFn` (ANSI), `NumResultColsFn`,
  `DescribeColFn`, `FetchFn`, `GetDataFn`, `CloseCursorFn`, `RowCountFn`,
  `ExecDirectFn`, `PrepareFn`, `ExecuteFn`, and `GetFunctionsFn`.
- Set `MOCK_SIDECAR_REPORT` to a file in the temp dir for the frame-count step;
  the mock logs only `request get_statistics` (it never echoes the filter
  values).

Setup: allocate the ENV, set `SQL_ATTR_ODBC_VERSION` to 3, allocate the DBC,
`SQLDriverConnect` with `DSN=mock;` (`SQL_NTS` -3, 128-byte output), allocate
one STMT, and use `wide(...)` buffers for the filters. A helper reads one row as
`[Option<String>; 13]` with ANSI `SQLGetData` (`SQL_C_CHAR` for text,
`SQL_C_SLONG` for `NON_UNIQUE`, `TYPE`, `ORDINAL_POSITION`, `CARDINALITY`, and
`PAGES`).

1. **`customers`.** `SQLStatisticsW(stmt, null, 0, null, 0,
   wide("customers"), -3, SQL_INDEX_ALL, SQL_QUICK)` -> `SQL_SUCCESS`;
   `SQLNumResultCols` 13; `SQLDescribeCol` 1-13 reports `TABLE_CAT`,
   `TABLE_SCHEM`, `TABLE_NAME`, `NON_UNIQUE`, `INDEX_QUALIFIER`, `INDEX_NAME`,
   `TYPE`, `ORDINAL_POSITION`, `COLUMN_NAME`, `ASC_OR_DESC`, `CARDINALITY`,
   `PAGES`, `FILTER_CONDITION`; `SQLFetch` `SQL_SUCCESS` and the row helper
   reads the table statistic (columns 1, 2, 4, 5, 6, 8, 9, 10, and 13 NULL;
   `TABLE_NAME` `customers`; `TYPE` 0; `CARDINALITY` 6; `PAGES` 1); the next
   `SQLFetch` `SQL_SUCCESS` and the helper reads `PK_customers` (`NON_UNIQUE`
   0, `INDEX_NAME` `PK_customers`, `TYPE` 1, `ORDINAL_POSITION` 1,
   `COLUMN_NAME` `customer_id`, `ASC_OR_DESC` `A`); the next `SQLFetch` is
   `SQL_NO_DATA`; `SQLRowCount` `-1`; ANSI `SQLGetDiagRec(stmt, 1, ...)` is
   `SQL_NO_DATA` (diagnostics cleared); `SQLCloseCursor` `SQL_SUCCESS`.
2. **ANSI parity.** ANSI `SQLStatistics(stmt, null, 0, null, 0,
   customers.as_mut_ptr(), -3, SQL_INDEX_ALL, SQL_QUICK)` -> `SQL_SUCCESS`;
   read the same 13-column count and the same two rows; assert equality with
   step 1, then close.
3. **`orders`.** `TableName` `wide("orders")`, `SQL_NTS` -> `SQL_SUCCESS`; two
   rows: table stat (`CARDINALITY` 7, `PAGES` 1) and `PK_orders`/`order_id`;
   `SQLFetch` then `SQL_NO_DATA`; row count `-1`; close.
4. **`SQL_INDEX_UNIQUE`.** `TableName` `wide("customers")`, `SQL_NTS`,
   `SQL_INDEX_UNIQUE` -> `SQL_SUCCESS`; two rows (the table statistic and the
   unique index); close.
5. **`SQL_ENSURE`.** Repeat with `SQL_QUICK` replaced by `SQL_ENSURE` ->
   `SQL_SUCCESS`; two rows; close.
6. **WCHAR-unit length.** `TableName` = `wide("customers")`, `NameLength3`
   **9**, other filters null -> `SQL_SUCCESS`; exactly two rows. A byte reading
   would have consumed four units (`cust`) and returned zero rows. Close.
7. **Literal, not a pattern.** `TableName` = `wide("c%")`, `SQL_NTS` ->
   `SQL_SUCCESS`; zero rows; row count 0. Then `TableName` =
   `wide("order_")`, `SQL_NTS` -> `SQL_SUCCESS`, zero rows. A search-pattern
   reading would have matched `customers` and `orders`. Close between calls.
8. **No match.** `TableName` = `wide("no_such_table_xyz")`, `SQL_NTS` ->
   `SQL_SUCCESS`; `SQLNumResultCols` 13; `SQLFetch` `SQL_NO_DATA`;
   `SQLRowCount` 0. Close.
9. **Empty string vs null.** In turn: `TableName` `wide("")` with
   `NameLength3` 0 -> `SQL_SUCCESS` and zero rows; `TableName` `wide("")` with
   `SQL_NTS` -> zero rows; each call closes its cursor. Then `TableName` null
   with the same `NameLength3` 0 -> `SQL_ERROR`, `diagnostic_state` `HY009`.
   Then all-null catalog/schema with `TableName` `customers` -> two rows again
   (null is unconstrained); close so the statement is idle for step 11.
10. **Catalog/schema forwarded.** With `TableName` `customers`: `CatalogName`
   `wide("flex_odbc_test")` `SQL_NTS` -> `SQL_SUCCESS`, zero rows;
   `SchemaName` `wide("dbo")` `SQL_NTS` -> zero rows; `CatalogName` `wide("")`
   `NameLength1` 0 -> zero rows; `SchemaName` `wide("")` `NameLength2` 0 ->
   zero rows. Close between calls. Null catalog/schema returns the two rows.
11. **Required `TableName`.** Null table with `NameLength3` 0 ->
    `SQL_ERROR`, `diagnostic_state` `HY009`; null table with `NameLength3`
    `-5` -> `SQL_ERROR`/`HY009` (the null check precedes the length read); a
    non-null catalog `wide("x")` with `-5` and a null table ->
    `SQL_ERROR`/`HY090` (the catalog read precedes the required check). The
    statement stays idle (`SQLNumResultCols` -> `SQL_ERROR`/`HY010`), proving
    nothing was installed. Capture the `request get_statistics` line count
    before and after and assert it did not change.
12. **Negative lengths.** For catalog and schema in turn, pass `-5` with a
    non-null `wide("x")` pointer and `TableName` `customers` `SQL_NTS` ->
    `SQL_ERROR`, `diagnostic_state` `HY090`. Then catalog/schema null and
    `TableName` `wide("customers")` with `-5` -> `SQL_ERROR`/`HY090`. The
    statement stays idle, and no `get_statistics` frame is added.
13. **Null pointer ignores the length.** Catalog and schema null with both
    `NameLength` set to `-5`, `TableName` `wide("customers")` `SQL_NTS` ->
    `SQL_SUCCESS` and two rows; close. A null `TableName` with `-5` is
    `HY009` (step 11), proving the required check, not `HY090`.
14. **Cursor state precedes the filters.** ANSI `SQLExecDirect` a two-column
    select (`select customer_id, name from customers`, `SQL_NTS`) ->
    `SQL_SUCCESS` (cursor open, nothing fetched); `SQLStatisticsW` with a null
    table and `NameLength3` 0 -> `SQL_ERROR`, `diagnostic_state` `24000`;
    repeat with `TableName` `wide("customers")` and `NameLength3` `-5` ->
    `SQL_ERROR`/`24000`; `SQLNumResultCols` still 2 (the cursor is untouched).
    `SQLCloseCursor` -> `SQL_SUCCESS`.
15. **Prepared state cleared.** ANSI `SQLPrepare` the same select (`SQL_NTS`)
    -> `SQL_SUCCESS`; `SQLStatisticsW` with `TableName` `customers` ->
    `SQL_SUCCESS`; `SQLCloseCursor` -> `SQL_SUCCESS`; `SQLExecute` ->
    `SQL_ERROR`, `diagnostic_state` `HY010`.
16. **Frames.** With `MOCK_SIDECAR_REPORT` set, count lines equal to
    `"request get_statistics"` before and after a successful wide call (+1),
    after a `-5` table length call (+0), and after a null-table call (+0). The
    mock does not echo the filter arguments; steps 3-10 are what prove the
    decoded filters reached the backend.
17. **Sidecar rejection.** Set `MOCK_SIDECAR_MODE=statistics-fail` and
    `MOCK_SIDECAR_SQLSTATE=HYT00` **before** allocating a second ENV (the mock
    reads its mode at process start), connect a second DBC, allocate a second
    STMT, and call `SQLStatisticsW` with `TableName` `customers` ->
    `SQL_ERROR`, `diagnostic_state` `HYT00`. Free the second STMT/DBC/ENV and
    remove the two variables.
18. **Transport failure.** Set `MOCK_SIDECAR_MODE=die-after-connect`, allocate
    a third ENV, connect, allocate a STMT, and call -> `SQL_ERROR`,
    `diagnostic_state` `08S01`. Free the handles and remove the variable.
19. **Function id.** ANSI `SQLGetFunctions(dbc, 53, &mut supported)` ->
    `SQL_SUCCESS`, `supported == SQL_TRUE`; the id is shared by both symbols
    and the bitmap is unchanged.
20. **Invalid handles.** `SQLStatisticsW(null, ...)` ->
    `SQL_INVALID_HANDLE`; `SQLStatisticsW(dbc, ...)` (a DBC token passed as a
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

- `sdk/abi-tests/tests/catalog.rs::statistics_through_the_dll` (line 3351: the
  13-column catalog, the `customers` table statistic and `PK_customers` index,
  the `SQL_INDEX_UNIQUE` form, the literal `c%` probe, the required-`TableName`
  `HY009`, the negative-length `HY090`, the open-cursor `24000` gate,
  prepared-state clearing, and the invalid handles through the DLL).
- `test-harness/tests/statement_statistics.rs`: the SDK conformance test of
  record for the ANSI channel (the 13 reference columns and types, both tables,
  `SQL_INDEX_UNIQUE`, the literal `c%`/`order_` probes, catalog/schema filters,
  null vs empty, `HY009`, `HY090`, `24000`, the prepared-state `HY010`, the
  `statistics-fail` mapping, and the null handle).
- Captured replay scenarios (unchanged): `sql_statistics_table`,
  `sql_statistics_table_orders`, `sql_statistics_unique_only`,
  `sql_statistics_reserved_ensure`, `sql_statistics_table_percent_literal`,
  `sql_statistics_table_underscore_literal`, `sql_statistics_schema`,
  `sql_statistics_schema_no_match`, `sql_statistics_catalog`,
  `sql_statistics_catalog_no_match`, `sql_statistics_no_match`,
  `sql_statistics_open_cursor`, `sql_statistics_after_prepare`,
  `sql_statistics_then_metadata`, `sql_statistics_then_fetch`,
  `sql_statistics_after_disconnect`, plus the `dm` scenarios
  `sql_statistics_all`, `sql_statistics_null_vs_empty`,
  `sql_statistics_negative_length`, `sql_statistics_stale_handle`, and
  `sql_statistics_null_handle`.

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, `SUPPORTED_CALLS`,
  and `KNOWN_CALLS` are unchanged; the replay runner keeps driving ANSI
  `SQLStatistics` only (its `"SQLStatistics"` mapping at
  `function_baseline_replay.rs`, line 1364, stays as it is).
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). The
  `replayable_scenarios_are_the_expected_set` list is unchanged; it already
  contains the sixteen `sql_statistics_*` flex/portable scenarios (lines
  2982-2997).
- Every existing `sql_statistics_*` scenario keeps its outcome: the sixteen
  flex/portable ones (`table`, `table_orders`, `unique_only`,
  `reserved_ensure`, `table_percent_literal`, `table_underscore_literal`,
  `schema`, `schema_no_match`, `catalog`, `catalog_no_match`, `no_match`,
  `open_cursor`, `after_prepare`, `then_metadata`, `then_fetch`,
  `after_disconnect`) replay green; the five `dm` ones (`all`, `null_vs_empty`,
  `negative_length`, `stale_handle`, `null_handle`) are never replayed.
  `SQLStatisticsW` does not touch the capture or the ANSI result.
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `set_env_attr_invalid_attribute`, `connect_empty_connection_string`, and
  `diag_rec_iteration` are unchanged.
- The Power BI Import fixture does not probe `SQLStatisticsW` (there is no
  `knownMissingFunctions` entry), so this change adds nothing to that fixture's
  replay set.
- Assertions: direct `assert_eq!` in the ABI test for the return code, the
  `SQLNumResultCols`/`SQLDescribeCol`/`SQLFetch`/`SQLGetData`/`SQLRowCount`
  result shape, the `SQLGetFunctions` answer, and untouched state;
  `diagnostic_state` for `HY009`, `HY090`, `24000`, `HY010`, `HYT00`, and
  `08S01`. No `step_matches` changes.

Per-scenario replay outcome (no capture scenario is added):

| Scenario | Oracle | Replay / portability |
|---|---|---|
| `statistics_w_table` | ABI 1 | no replay (reference-derived ABI) |
| `statistics_w_matches_ansi` | ABI 2 | no replay |
| `statistics_w_table_orders` | ABI 3 | no replay |
| `statistics_w_unique_only` | ABI 4 | no replay |
| `statistics_w_reserved_ensure` | ABI 5 | no replay |
| `statistics_w_length_counts_wchar_units` | ABI 6 | no replay |
| `statistics_w_literal_not_pattern` | ABI 7 | no replay |
| `statistics_w_no_match` | ABI 8 | no replay |
| `statistics_w_empty_string_vs_null` | ABI 9 | no replay |
| `statistics_w_catalog_schema_forwarded` | ABI 10 | no replay |
| `statistics_w_required_table_null` | ABI 11 | no replay |
| `statistics_w_negative_name_length` | ABI 12 | no replay |
| `statistics_w_null_pointer_ignores_length` | ABI 13 | no replay |
| `statistics_w_cursor_state_precedes_length` | ABI 14 | no replay |
| `statistics_w_clears_prepared_state` | ABI 15 | no replay |
| `statistics_w_forwards_get_statistics` | ABI 16 | no replay |
| `statistics_w_sidecar_rejection` | ABI 17 | no replay |
| `statistics_w_transport_failure` | ABI 18 | no replay |
| `statistics_w_get_functions_id` | ABI 19 | no replay |
| `statistics_w_invalid_handles` | ABI 20 | no replay (dm reference-only) |

## Shared-file updates (coder)

Numbers recomputed from the tree on this branch; do not copy them from the
brief.

- `sdk/abi-tests/exported-symbols.txt`: add `"SQLStatisticsW"` after
  `"SQLStatistics"`. `sdk/abi-tests/tests/export_table.rs` compares the actual
  DLL export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` then covers the
  symbol. Add `StatisticsWFn` (beside
  `StatisticsFn`, line 259) and `statistics_w_through_the_dll`.
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/developer/conformance-matrix.md`: title "the 70 exports" -> "the 71 exports"
  (line 1); add a `SQLStatisticsW` row after `SQLStatistics` (line 82) with
  UTF-16LE filters, `SQLWCHAR`-counted `NameLength1..3`, `Unique`/`Reserved` as
  `SQLUSMALLINT` numerics forwarded verbatim, all three names as literal values
  (never patterns), a null `TableName` as `HY009` and a null catalog/schema as
  the unconstrained filter (`""` denotes the empty catalog/schema), a negative
  length other than `SQL_NTS` on a non-null pointer as `HY090`, the open-cursor
  `24000` gate before the filter reads and the required check, the identical
  13-column result set, and the inherited `HYT00`/`HY000`/`08S01` mapping;
  reference-derived, ABI `statistics_w_through_the_dll`. Extend the no-capture
  note (lines 124-145) from twenty-three to twenty-four wide entrypoints and
  name `SQLStatisticsW`; add it to the `SQLWCHAR`-unit list (the paragraph at
  lines 134-140).
- `docs/handoff.md`: "70 exports" -> 71 (line 29); add `SQLStatisticsW` to the
  surface list (line 33) and to the wide lists (lines 38 and 40-45); change
  "twenty-three Phase 5 wide entrypoints" to twenty-four (line 40); remove
  `SQLStatisticsW` from the remaining W-list (lines 46-48 and 57-61). The
  replay counts are unchanged.
- `DEVELOPMENT.md`: "the 70 exports" -> 71 (line 206); the ABI test row `38`
  -> `39` (line 175); the `ffi/statement.rs` description that names "the ANSI
  `SQLStatistics`" (line 93) -> "`SQLStatistics` (with its wide
  `SQLStatisticsW`)".
- `docs/archive/roadmap.md`: Phase 5 ledger line (line 731) — add `SQLStatisticsW` to
  the landed wide list and change the remaining W-list from "the
  statistics/procedure/privilege catalog W forms" to "the
  procedure/privilege catalog W forms".
- `sdk/src/odbc/ffi/mod.rs`: add `SQLStatisticsW` to the `statement` re-export
  list (line 43).
- `sdk/src/odbc/functions.rs`: **no change.** `SQL_API_SQLSTATISTICS` (53)
  covers both symbols and is already `true` (line 116).
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 49)`. Update the comment (lines 146-150) to "71
  exported symbols over 47 supported ids (the twenty-four W symbols share ids
  6, 7, 8, 11, 17, 19, 21, 40, 41, 45, 47, 53, 54, 60, 62, 65, 1007, 1008,
  1010, 1011, 1014, 1016, 1017, and 1020)".
- `sdk/src/odbc/ffi/statement.rs`: add `SQLStatisticsW` beside the ANSI
  entrypoint under `guard_with_handle` + the same
  handle/connection/cursor/filter order. Prefer factoring the shared flow out
  of `statistics` the way `foreign_keys(...)` serves both forms, with a `wide`
  flag selecting `read_wide_filter`; keep the catalog/schema reads before the
  `TableName` null check and the null check before the table length read.
  Reuse `StatisticsFilters`, the existing `get_statistics` request,
  `begin_catalog_call`, and `install_catalog_result`. `Unique`/`Reserved`
  stay `SQLUSMALLINT` and are forwarded verbatim. No protocol change.
- The mock and the CSV samples: **no change.** They already answer
  `get_statistics` and expose the sample statistics rows; the width is a
  host-boundary concern only.
- `.claude/rules/odbc-behavior.md` and `.claude/rules/wire-protocol.md`:
  **architect-owned.** The `SQLStatistics` bullet says "ANSI only" and the wide
  count/list is stale; the wide slice does not make writes under `.claude/` a
  coder task. When permitted, add `SQLStatisticsW` (UTF-16LE filters,
  `SQLWCHAR`-counted `NameLength1..3`, literal names, null `TableName`
  `HY009`, null catalog/schema unconstrained, negative other than `SQL_NTS`
  `HY090`, open-cursor gate first, the 13-column result set) and the wide
  count/list; `get_statistics` belongs in the wire-protocol envelope list.

## Conflicts / pending

- **No SQL Server capture exists** for `SQLStatisticsW`; the ANSI
  `sql_statistics_*` captures and the direct-FFI ABI test are the only oracle.
  The SQL Server ANSI driver exports no W entrypoint and CI has no SQL Server,
  so no capture is possible for the wide form; the capture-based replay set is
  unchanged.
- **The function page is silent on the null-pointer rule for
  `CatalogName`/`SchemaName`.** The Arguments section states only the
  empty-string semantics and the metadata-id behavior; the landed ANSI host
  (`read_filter`) defines a null catalog/schema as the unconstrained filter.
  The wide form mirrors ANSI; this is a documented reference gap, not a capture
  conflict.
- **`HY009` is host-produced for a null `TableName`.** The reference marks the
  row (DM) and the phase-5 capture shows the Driver Manager producing it
  (`flex/dm`); the direct-FFI wide test calls the DLL, so the host produces the
  same `SQL_ERROR`/`HY009` (the same producer difference already documented
  for `HY090`). The `SQL_ATTR_METADATA_ID == SQL_TRUE` null catalog/schema
  `HY009` paths are reference-derived phase-5 scenarios (the attribute is
  implemented; this wide fixture leaves it at the `SQL_FALSE` default).
- **`HY100`/`HY101` are not produced by this host.** The ANSI host forwards
  `Unique`/`Reserved` verbatim and validates neither; the wide form mirrors it.
  Both SQLSTATEs are (DM), so a direct-FFI call with an out-of-range option is
  not rejected. This is an inherited ANSI gap, not pinned by a scenario; a
  host-side validation change would be a separate ANSI+wide slice.
- **Catalog/schema matching is backend-owned, and the mock models the sample's
  catalog/schema as NULL.** Any non-null `CatalogName`/`SchemaName` filter
  (literal or `""`) yields zero rows; the reference's "`""` denotes tables
  without a catalog/schema" is not positively staged, matching the
  `SQLTablesW`/`SQLColumnsW`/`SQLPrimaryKeysW`/`SQLForeignKeysW` precedent.
- **The mock cannot echo catalog filter arguments.** `MOCK_SIDECAR_REPORT`
  logs only `request get_statistics`, so no ABI step asserts the forwarded
  string bytes. The literal, empty/null, catalog/schema, option, and unit-count
  steps prove the decoded filters reached the backend through their result
  sets.
- **Non-ASCII filters cannot be positively staged.** The sample tables and
  columns are ASCII, so a non-ASCII filter yields an empty result and cannot
  prove exact code-point round-tripping. The ABI test asserts ASCII text and
  unit counts; the UTF-16 decode itself is covered by
  `strings.rs::wide_non_ascii_round_trips`.
- **A malformed but successful catalog reply is still `HY000`-deferred**
  (`docs/archive/deferred.md`, 2026-12-03, open). There is no mock mode for it; the
  wide form inherits the ANSI gap and is not tested for it here.
- **The `HY090` "maximum length exceeded" row is unreachable** through
  `SQLSMALLINT` lengths (resolved decision 2) and is not tested.
- **Captured rows are not portable.** SQL Server returns its own catalog
  (`flex_odbc_test`), schema (`dbo`), index names (`PK_customers`,
  `PK_orders`), cardinalities, and page counts. The ABI test pins only the
  mock's sample catalog rows; no capture value is matched.
