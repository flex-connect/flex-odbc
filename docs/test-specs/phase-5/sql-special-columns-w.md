# SQLSpecialColumnsW (Phase 5)

## Reference

- [SQLSpecialColumns function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlspecialcolumns-function?view=sql-server-ver17)
  (fetched 2026-12-08; source of the digest: the Syntax block, all ten
  argument paragraphs including the required-`TableName` sentence, the Returns
  line, the complete Diagnostics/SQLSTATE table, and the Comments on the
  literal names, the empty-result-set rule, the `SCOPE` ordering, and the
  eight-column result set)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  (fetched 2026-12-08; states count-of-characters vs count-of-bytes, defines
  count-of-characters as WCHAR (16-bit words) for Unicode functions, and lists
  `SQLSpecialColumns` among the functions with ANSI and W versions)
- Windows SDK `um/sql.h` (10.0.26100.0) for `SQLWCHAR`, `SQLSMALLINT`,
  `SQLUSMALLINT`, `SQLRETURN`, and `SQL_NTS`; `um/sqlext.h` for the catalog
  SQLSTATEs and the `SQL_BEST_ROWID` (1), `SQL_ROWVER` (2),
  `SQL_SCOPE_CURROW` (0), `SQL_SCOPE_TRANSACTION` (1),
  `SQL_SCOPE_SESSION` (2), `SQL_NO_NULLS` (0), `SQL_NULLABLE` (1),
  `SQL_PC_UNKNOWN` (0), `SQL_PC_NOT_PSEUDO` (1), and `SQL_PC_PSEUDO` (2)
  constants.

The `sqlspecialcolumnsw-function` URL in the task brief returns HTTP 404;
Microsoft documents the function once, on the ANSI page above, and the Unicode
Function Arguments page defines the W substitution. The digest is therefore
taken from the canonical function page, with the wide signature added
explicitly below.

This is a **reference-derived spec**. There is no SQL Server capture for the
wide entrypoint: the SQL Server ANSI driver exports no W entrypoint, CI has no
SQL Server, and `SQLSpecialColumns` is a sidecar-backed catalog function whose
captured rows are SQL-Server-specific. No `ScenarioDefinition` is added and
`test-data/expected/function-baselines.json`, `REQUIRED_SCENARIOS`, and
`test-data/expected/*` are unchanged. The precedents are
`docs/test-specs/phase-5/sql-special-columns.md` (the landed ANSI behavior this
form mirrors), `docs/test-specs/phase-5/sql-statistics-w.md` (the closest wide
catalog spec and the spec shape), and the landed ANSI test of record
`sdk/abi-tests/tests/catalog.rs::special_columns_through_the_dll`.

The target is `SQLSpecialColumnsW` only (D18). The ANSI `SQLSpecialColumns` is
landed on `main` (PR #237, commit `a9ccc71`; `sdk/src/odbc/ffi/statement.rs`,
shared body at line 2941, export at line 3097) and is the behavioral template:
it validates the handle and connection, runs the open-cursor gate, validates
`IdentifierType`, reads the three literal filters, rejects a null `TableName`
with `HY009`, forwards the filters plus `Scope`/`Nullable` in a
`get_special_columns` request, and installs the reply's eight-column `Result`
and first `Page`. The wide form changes only the boundary: the three name
pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..3` count `SQLWCHAR`
(16-bit) units. `IdentifierType`, `Scope`, and `Nullable` stay `SQLSMALLINT`
numerics. No protocol frame is added and the sidecar is unaware of the width.

## Reference digest

Verbatim from the page above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLSpecialColumns(
     SQLHSTMT      StatementHandle,
     SQLSMALLINT   IdentifierType,
     SQLCHAR *     CatalogName,
     SQLSMALLINT   NameLength1,
     SQLCHAR *     SchemaName,
     SQLSMALLINT   NameLength2,
     SQLCHAR *     TableName,
     SQLSMALLINT   NameLength3,
     SQLSMALLINT   Scope,
     SQLSMALLINT   Nullable);
```

The wide form `SQLSpecialColumnsW` substitutes `SQLWCHAR *` for each of the
three name pointers; the three `NameLength` arguments stay `SQLSMALLINT` and
count `SQLWCHAR` units (see "Unicode argument units"). `IdentifierType`,
`Scope`, and `Nullable` stay `SQLSMALLINT`:

```cpp
SQLRETURN SQLSpecialColumnsW(
     SQLHSTMT      StatementHandle,
     SQLSMALLINT   IdentifierType,
     SQLWCHAR *    CatalogName,
     SQLSMALLINT   NameLength1,
     SQLWCHAR *    SchemaName,
     SQLSMALLINT   NameLength2,
     SQLWCHAR *    TableName,
     SQLSMALLINT   NameLength3,
     SQLSMALLINT   Scope,
     SQLSMALLINT   Nullable);
```

### Arguments

*StatementHandle* [Input] Statement handle.

*IdentifierType* [Input] Type of column to return. Must be one of the following values:

SQL\_BEST\_ROWID: Returns the optimal column or set of columns that, by retrieving values from the column or columns, allows any row in the specified table to be uniquely identified. A column can be either a pseudo-column specifically designed for this purpose (as in Oracle ROWID or Ingres TID) or the column or columns of any unique index for the table.

SQL\_ROWVER: Returns the column or columns in the specified table, if any, that are automatically updated by the data source when any value in the row is updated by any transaction (as in SQLBase ROWID or Sybase TIMESTAMP).

*CatalogName* [Input] Catalog name for the table. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, an empty string ("") denotes those tables that do not have catalogs. *CatalogName* cannot contain a string search pattern.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE, *CatalogName* is treated as an identifier and its case is not significant. If it is SQL\_FALSE, *CatalogName* is an ordinary argument; it is treated literally, and its case is significant. For more information, see [Arguments in Catalog Functions](../develop-app/arguments-in-catalog-functions).

*NameLength1* [Input] Length in characters of \**CatalogName*.

*SchemaName* [Input] Schema name for the table. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, an empty string ("") denotes those tables that do not have schemas. *SchemaName* cannot contain a string search pattern.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE, *SchemaName* is treated as an identifier and its case is not significant. If it is SQL\_FALSE, *SchemaName* is an ordinary argument; it is treated literally, and its case is significant.

*NameLength2* [Input] Length in characters of \**SchemaName*.

*TableName* [Input] Table name. This argument cannot be a null pointer. *TableName* cannot contain a string search pattern.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE, *TableName* is treated as an identifier and its case is not significant. If it is SQL\_FALSE, *TableName* is an ordinary argument; it is treated literally, and its case is significant.

*NameLength3* [Input] Length in characters of \**TableName*.

*Scope* [Input] Minimum required scope of the rowid. The returned rowid may be of greater scope. Must be one of the following:

SQL\_SCOPE\_CURROW: The rowid is guaranteed to be valid only while positioned on that row. A later reselect using rowid may not return a row if the row was updated or deleted by another transaction.

SQL\_SCOPE\_TRANSACTION: The rowid is guaranteed to be valid for the duration of the current transaction.

SQL\_SCOPE\_SESSION: The rowid is guaranteed to be valid for the duration of the session (across transaction boundaries).

*Nullable* [Input] Determines whether to return special columns that can have a NULL value. Must be one of the following:

SQL\_NO\_NULLS: Exclude special columns that can have NULL values. Some drivers cannot support SQL\_NO\_NULLS, and these drivers will return an empty result set if SQL\_NO\_NULLS was specified. Applications should be prepared for this case and request SQL\_NO\_NULLS only if it is absolutely required.

SQL\_NULLABLE: Return special columns even if they can have NULL values.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLSTATE (Diagnostics)

When **SQLSpecialColumns** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The following table lists the SQLSTATE values commonly returned by **SQLSpecialColumns** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL\_NO\_DATA and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL\_NO\_DATA. A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | The *TableName* argument was a null pointer. The SQL\_ATTR\_METADATA\_ID statement attribute was set to SQL\_TRUE, the *CatalogName* argument was a null pointer, and the SQL\_CATALOG\_NAME *InfoType* returns that catalog names are supported. (DM) The SQL\_ATTR\_METADATA\_ID statement attribute was set to SQL\_TRUE, and the *SchemaName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This function was still executing when **SQLSpecialColumns** was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the length arguments was less than 0 but not equal to SQL\_NTS. The value of one of the length arguments exceeded the maximum length value for the corresponding name. The maximum length of each name can be obtained by calling **SQLGetInfo** with the *InfoType* values: SQL\_MAX\_CATALOG\_NAME\_LEN, SQL\_MAX\_SCHEMA\_NAME\_LEN, or SQL\_MAX\_TABLE\_NAME\_LEN. |
| HY097 | Column type out of range | (DM) An invalid *IdentifierType* value was specified. |
| HY098 | Scope type out of range | (DM) An invalid *Scope* value was specified. |
| HY099 | Nullable type out of range | (DM) An invalid *Nullable* value was specified. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A catalog was specified, and the driver or data source does not support catalogs. A schema was specified, and the driver or data source does not support schemas. The combination of the current settings of the SQL\_ATTR\_CONCURRENCY and SQL\_ATTR\_CURSOR\_TYPE statement attributes was not supported by the driver or data source. The SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_VARIABLE, and the SQL\_ATTR\_CURSOR\_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the requested result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Comments (arguments and result set)

When the *IdentifierType* argument is SQL\_BEST\_ROWID, **SQLSpecialColumns** returns the column or columns that uniquely identify each row in the table. These columns can always be used in a *select-list* or **WHERE** clause. **SQLColumns**, which is used to return a variety of information on the columns of a table, does not necessarily return the columns that uniquely identify each row, or columns that are automatically updated when any value in the row is updated by a transaction. For example, **SQLColumns** might not return the Oracle pseudo-column ROWID. This is why **SQLSpecialColumns** is used to return these columns. For more information, see [Uses of Catalog Data](../develop-app/uses-of-catalog-data).

Note

For more information on the general use, arguments, and returned data of ODBC catalog functions, see [Catalog Functions](../develop-app/catalog-functions).

If there are no columns that uniquely identify each row in the table, **SQLSpecialColumns** returns a rowset with no rows; a subsequent call to **SQLFetch** or **SQLFetchScroll** on the statement returns SQL\_NO\_DATA.

If the *IdentifierType*, *Scope*, or *Nullable* arguments specify characteristics that are not supported by the data source, **SQLSpecialColumns** returns an empty result set.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE, the *CatalogName*, *SchemaName*, and *TableName* arguments are treated as identifiers, so they cannot be set to a null pointer in certain situations. (For more information, see [Arguments in Catalog Functions](../develop-app/arguments-in-catalog-functions).)

**SQLSpecialColumns** returns the results as a standard result set, ordered by SCOPE.

The following columns have been renamed for ODBC *3.x*. The column name changes do not affect backward compatibility because applications bind by column number.

| ODBC 2.0 column | ODBC*3.x*column |
| --- | --- |
| PRECISION | COLUMN\_SIZE |
| LENGTH | BUFFER\_LENGTH |
| SCALE | DECIMAL\_DIGITS |

To determine the actual length of the COLUMN\_NAME column, an application can call **SQLGetInfo** with the SQL\_MAX\_COLUMN\_NAME\_LEN option.

The following table lists the columns in the result set. Additional columns beyond column 8 (PSEUDO\_COLUMN) can be defined by the driver. An application should gain access to driver-specific columns by counting down from the end of the result set rather than specifying an explicit ordinal position. For more information, see [Data Returned by Catalog Functions](../develop-app/data-returned-by-catalog-functions).

| Column name | Column number | Data type | Comments |
| --- | --- | --- | --- |
| SCOPE (ODBC 1.0) | 1 | Smallint | Actual scope of the rowid. Contains one of the following values: SQL\_SCOPE\_CURROW SQL\_SCOPE\_TRANSACTION SQL\_SCOPE\_SESSION NULL is returned when *IdentifierType* is SQL\_ROWVER. For a description of each value, see the description of *Scope* in "Syntax," earlier in this section. |
| COLUMN\_NAME (ODBC 1.0) | 2 | Varchar not NULL | Column name. The driver returns an empty string for a column that does not have a name. |
| DATA\_TYPE (ODBC 1.0) | 3 | Smallint not NULL | SQL data type. This can be an ODBC SQL data type or a driver-specific SQL data type. For a list of valid ODBC SQL data types, see [SQL Data Types](../appendixes/sql-data-types). For information about driver-specific SQL data types, see the driver's documentation. |
| TYPE\_NAME (ODBC 1.0) | 4 | Varchar not NULL | Data source-dependent data type name; for example, "CHAR", "VARCHAR", "MONEY", "LONG VARBINARY", or "CHAR ( ) FOR BIT DATA". |
| COLUMN\_SIZE (ODBC 1.0) | 5 | Integer | The size of the column on the data source. For more information concerning column size, see [Column Size, Decimal Digits, Transfer Octet Length, and Display Size](../appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size). |
| BUFFER\_LENGTH (ODBC 1.0) | 6 | Integer | The length in bytes of data transferred on an **SQLGetData** or **SQLFetch** operation if SQL\_C\_DEFAULT is specified. For numeric data, this size may be different than the size of the data stored on the data source. This value might differ from COLUMN\_SIZE column for character data. For more information, see [Column Size, Decimal Digits, Transfer Octet Length, and Display Size](../appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size). |
| DECIMAL\_DIGITS (ODBC 1.0) | 7 | Smallint | The decimal digits of the column on the data source. NULL is returned for data types where decimal digits are not applicable. For more information concerning decimal digits, see [Column Size, Decimal Digits, Transfer Octet Length, and Display Size](../appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size). |
| PSEUDO\_COLUMN (ODBC 2.0) | 8 | Smallint | Indicates whether the column is a pseudo-column, such as Oracle ROWID: SQL\_PC\_UNKNOWN SQL\_PC\_NOT\_PSEUDO SQL\_PC\_PSEUDO **Note:** For maximum interoperability, pseudo-columns should not be quoted with the identifier quote character returned by **SQLGetInfo**. |

After the application retrieves values for SQL\_BEST\_ROWID, the application can use these values to reselect that row within the defined scope. The **SELECT** statement is guaranteed to return either no rows or one row.

If an application reselects a row based on the rowid column or columns and the row is not found, the application can assume that the row was deleted or the rowid columns were modified. The opposite is not true: even if the rowid has not changed, the other columns in the row may have changed.

Columns returned for column type SQL\_BEST\_ROWID are useful for applications that need to scroll forward and back within a result set to retrieve the most recent data from a set of rows. The column or columns of the rowid are guaranteed not to change while positioned on that row.

The column or columns of the rowid may remain valid even when the cursor is not positioned on the row; the application can determine this by checking the SCOPE column in the result set.

Columns returned for column type SQL\_ROWVER are useful for applications that need the ability to check whether any columns in a given row have been updated while the row was reselected using the rowid. For example, after reselecting a row using rowid, the application can compare the previous values in the SQL\_ROWVER columns to the ones just fetched. If the value in a SQL\_ROWVER column differs from the previous value, the application can alert the user that data on the display has changed.

### Argument rules (from Arguments and Comments)

- **All three names are literal values, not search patterns.** `CatalogName`,
  `SchemaName`, and `TableName` each "cannot contain a string search pattern."
  `%` and `_` match themselves.
- **`TableName` is required.** "This argument cannot be a null pointer." The
  reference's `HY009` row: "The *TableName* argument was a null pointer."
- **Empty string for catalog/schema.** "an empty string ("") denotes those
  tables that do not have catalogs" (`CatalogName`), and the analogous sentence
  for `SchemaName`.
- **`SQL_ATTR_METADATA_ID` is implemented** at statement and connection scope
  (phase 5; `docs/test-specs/phase-5/sql-attributes.md`), default `SQL_FALSE`.
  "If it is SQL\_FALSE, *CatalogName* is an ordinary argument; it is treated
  literally, and its case is significant" (the same for
  `SchemaName`/`TableName`); under `SQL_TRUE` all three are identifiers.
- **`IdentifierType`.** `SQL_BEST_ROWID` (1) or `SQL_ROWVER` (2); an invalid
  value is `HY097` (DM).
- **`Scope`.** `SQL_SCOPE_CURROW` (0), `SQL_SCOPE_TRANSACTION` (1), or
  `SQL_SCOPE_SESSION` (2); an invalid value is `HY098` (DM).
- **`Nullable`.** `SQL_NO_NULLS` (0) or `SQL_NULLABLE` (1); an invalid value is
  `HY099` (DM).
- **Empty result set.** "If the *IdentifierType*, *Scope*, or *Nullable*
  arguments specify characteristics that are not supported by the data source,
  **SQLSpecialColumns** returns an empty result set."
- **Result-set order and columns.** "returns the results as a standard result
  set, ordered by SCOPE." The eight columns are `SCOPE`, `COLUMN_NAME`,
  `DATA_TYPE`, `TYPE_NAME`, `COLUMN_SIZE`, `BUFFER_LENGTH`, `DECIMAL_DIGITS`,
  `PSEUDO_COLUMN`, in that order. "Additional columns beyond column 8
  (PSEUDO\_COLUMN) can be defined by the driver."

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

The Unicode page's list of functions that support both Unicode (W) and ANSI
(A) versions includes `SQLSpecialColumns`.

## Resolved decisions

These decisions are reference-derived (there is no capture for the wide
entrypoint) and follow the landed ANSI behavior unless the boundary differs.

### 1. `NameLength1..3` count `SQLWCHAR` units (16-bit words), not bytes

The function page defines each as "Length in characters of
*CatalogName*/...". The Unicode page says that for "Unicode functions that
always return or take strings or length arguments, the arguments are passed as
count-of-characters", and that "Count-of-characters refers to ... the number of
WCHAR (16-bit words) for UNICODE functions." `SQLSpecialColumnsW` takes only
string/length arguments and numeric options (no server length information and
no opaque transfer-size argument), so it is not the `SQLGetInfoW`
count-of-bytes exception. Therefore:

- Each `NameLengthN` is the `SQLWCHAR` count of the corresponding buffer,
  including or excluding the NUL as the application chooses (a positive length
  selects that many units; `SQL_NTS` scans to the NUL).
- A non-BMP character is a surrogate pair and counts as two units.
- The ANSI form counts bytes in the active code page (its `SQLCHAR` length).
- `IdentifierType`, `Scope`, and `Nullable` are `SQLSMALLINT` numerics,
  unchanged.

Consequence for the ABI test: `TableName` `customers` with `NameLength3 == 9`
selects the sample row. Had the length been interpreted as bytes, only the
first four units (`cust`) would have been read (an unknown table, zero rows).
The literal `c%` probe cannot pin the unit count here (both `c` and `c%` are
literal and match nothing), so the explicit nine-unit name is the decisive
probe.

### 2. `SQL_NTS` and negative lengths

- `SQL_NTS` (-3) scans to the first NUL unit, bounded by the host's
  `MAX_STRING_UNITS` (524,288 units).
- Any other negative length is `SQL_ERROR`/`HY090` ("(DM) The value of one of
  the length arguments was less than 0 but not equal to SQL\_NTS"), for a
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
`SQL_BEST_ROWID`/`SQL_SCOPE_CURROW` primary-key column, with NULL
catalog/schema.

- All three null -> `HY009` (the required table), not an unfiltered list.
- `TableName` empty (`""`, length 0 or `SQL_NTS`) -> only the empty table name,
  so zero rows.
- `CatalogName`/`SchemaName` empty or non-null -> the mock models the sample's
  catalog and schema as NULL, so any non-null filter yields zero rows (see
  "Conflicts / pending").
- A null catalog/schema pointer with a negative `NameLength` succeeds
  (unconstrained); a non-null pointer with the same negative length is
  `HY090`.

### 4. Ordered argument reads

The ANSI operation is evaluated left to right, with the required check between
the schema read and the table read: catalog, schema, `TableName` null, table.
`IdentifierType` is validated before the filter reads; `Scope` and `Nullable`
are numeric and are not validated by the host. All length failures post the
same `HY090`, so the relative order among the three length checks is **not
observable**; what is observable is:

- `SQL_INVALID_HANDLE` (null, wrong-type, stale/freed, disconnected) precedes
  everything and carries no diagnostic.
- The open-cursor `24000` check precedes the `IdentifierType` check and the
  filter reads, so an open cursor with an invalid identifier or a null table is
  `24000`.
- `IdentifierType` precedes the filter reads, so an invalid identifier with a
  null table is `HY097`, not `HY009`.
- The catalog read precedes the required `TableName` check, so a non-null
  catalog with a negative length and a null table is `HY090`, not `HY009`.
- The `TableName` null check precedes reading its length, so a null table with
  `NameLength3` -5 is `HY009`, not `HY090`.
- The filter reads precede the `get_env` lookup (`08001`) and the request, so a
  bad length, an invalid identifier, or a null table sends no
  `get_special_columns` frame.
- A null catalog/schema suppresses its own length error; a bad length on a
  non-null argument still yields `HY090`.

### 5. `HY009` and `HY097`: host-produced for direct FFI; `HY098`/`HY099` stay DM-only

`HY009` is **produced by this host** for a null `TableName`, matching the
reference's "The *TableName* argument was a null pointer" row and the ANSI
capture (`sql_special_columns_null_table`). `SQL_ATTR_METADATA_ID` is
implemented at statement and connection scope (phase 5; the sidecar resolves
statement setting, else connection setting, else `SQL_FALSE`), so under
effective `SQL_TRUE` all three names are identifiers and a null
`CatalogName`/`SchemaName` is also `HY009` (`CatalogName` included because
`SQL_CATALOG_NAME` returns `"Y"`). Those paths are reference-derived phase-5
scenarios (`special_columns_metadata_id_true_*`,
`wide_metadata_id_true_identifier_semantics`); this wide fixture keeps the
captured `SQL_FALSE` default, and the wide form mirrors ANSI.

`HY097` is marked (DM) in the reference, and the ANSI host deliberately
reproduces it for direct-FFI callers by rejecting an `IdentifierType` other
than `SQL_BEST_ROWID`/`SQL_ROWVER` before any request. The wide form inherits
that check unchanged.

`HY098` and `HY099` are not produced by this host: `Scope` and `Nullable` are
forwarded verbatim and the backend decides. A direct-FFI call with an
out-of-range `Scope`/`Nullable` is not rejected by the host (the mock still
returns a successful result). This is the same inherited ANSI gap recorded in
"Conflicts / pending".

### 6. Cursor state: an open cursor is `24000`, before any state change

The ANSI host checks `handles::lock(&stmt.result).is_some()` after clearing
diagnostics and before validating `IdentifierType` or reading the filters. The
reference's `24000` row covers both "`SQLFetch` was called" and "`SQLFetch` had
not been called"; the host reports `24000` for any open cursor. The open cursor
is not replaced or closed. The wide form must apply the same check at the same
point.

### 7. `SQLDisconnect` leaves a disconnected statement, not `08003`

`SQLDisconnect` invalidates the connection's live statement handles (D1), so a
call on a previously live statement is `SQL_INVALID_HANDLE`, never `08003`.
`08003` is not produced by `SQLSpecialColumns` in any reachable state (a
statement cannot be allocated without an open connection). The wide form
inherits this.

### 8. Result-set handling, metadata, and truncation are unchanged

`SQLSpecialColumnsW` writes no application buffer. A successful call installs
the sidecar reply's eight-column `Result` and first `Page` through the same
`install_catalog_result` path as ANSI, so `SQLNumResultCols`, `SQLFetch`,
`SQLGetData`, `SQLBindCol`, `SQLDescribeCol`, `SQLColAttribute`, and
`SQLRowCount` read it exactly as they do after ANSI `SQLSpecialColumns`. The
mock's metadata (the reference shape) keeps `SCOPE`, `DATA_TYPE`,
`DECIMAL_DIGITS`, and `PSEUDO_COLUMN` as `SQL_SMALLINT`; `COLUMN_NAME` and
`TYPE_NAME` as `SQL_WVARCHAR(128)`; and `COLUMN_SIZE`/`BUFFER_LENGTH` as
`SQL_INTEGER`. Truncation is a `SQLGetData`/`SQLBindCol` concern, not a
`SQLSpecialColumnsW` concern; no `01004` is posted by this function. Later pages
are fetched through the existing `fetch` request keyed by
`(connection_id, statement_id)`.

### 9. Sidecar mapping is inherited unchanged

- A sidecar rejection is mapped from the operation reply's `sql_state` (empty ->
  `HY000`); the mock's `special-columns-fail` mode mirrors the other catalog
  failures.
- An unexpected response (not an `Operation`) is `HY000`.
- A transport failure is `08S01` and shuts the sidecar down.
- A successful reply installs the catalog result; a failure leaves the statement
  idle (`begin_catalog_call` already cleared the query, prepared state, result,
  and IRD before the request).
- `get_env` failing (environment token missing) is `08001`; this is a defensive
  path and is not staged.

### 10. `SQLGetFunctions` id

`SQL_API_SQLSPECIALCOLUMNS` is **52** (`sdk/src/odbc/functions.rs`, line 115)
and is already `true`. The wide symbol shares id 52 with the ANSI symbol,
exactly as the other wide symbols share their ANSI ids. The supported bitmap
and the individual answers do not change; only the export count and the
wide-id comment in `test-harness/tests/connection_get_functions.rs` need
updating.

### 11. `IdentifierType`/`Scope`/`Nullable` are forwarded verbatim

The ANSI host validates `IdentifierType` (`SQL_BEST_ROWID`/`SQL_ROWVER`) and
forwards `Scope`/`Nullable` verbatim in `SpecialColumnFilters`. The wide form
mirrors it: the same three numeric values are forwarded unchanged, the mock's
`filtered_special_columns` uses only `IdentifierType`, `Scope`, the catalog,
the schema, and the table, and the width changes only the three name pointers
and their lengths. `Nullable` is not observable in the mock's filtered result;
the ABI test can only prove that the alternate value is accepted and forwarded
without rejection.

### 12. Empty result sets are successful

The reference says an unsupported `IdentifierType`/`Scope`/`Nullable`
combination and a table with no identifying columns both return an empty
result set. The host maps the mock's successful empty reply to `SQL_SUCCESS`
with an installed eight-column cursor; `SQLFetch` is `SQL_NO_DATA` and
`SQLRowCount` is `0`.

## Host behavior contract

`SQLSpecialColumnsW` mirrors ANSI `SQLSpecialColumns`; only the three name
pointers and their lengths change. Validation and call order, checked in this
order:

1. **Handle.** `guard_with_handle(SQL_HANDLE_STMT, ...)`; null, wrong-type,
   bogus, or stale/freed token -> `SQL_INVALID_HANDLE`, no diagnostic.
2. **Connection.** Resolve the statement's DBC; a disconnected connection ->
   `SQL_INVALID_HANDLE` (the state `SQLDisconnect` leaves behind, D1). Not
   `08003`.
3. **Clear diagnostics** (`stmt.diags.clear()`).
4. **Open cursor.** A result currently installed on the statement ->
   `SQL_ERROR`/`24000`, before validating the identifier or reading any filter,
   and without changing state.
5. **`IdentifierType`.** A value other than `SQL_BEST_ROWID`/`SQL_ROWVER` ->
   `SQL_ERROR`/`HY097`, before reading any filter.
6. **Read catalog and schema**, left to right, each with `read_wide_filter`:
   null -> `None`; otherwise `SQL_NTS` scans, a negative other than `SQL_NTS` ->
   `SQL_ERROR`/`HY090` (nothing written, no request), a positive length selects
   that many units.
7. **Required table.** A null `TableName` pointer -> `SQL_ERROR`/`HY009`
   (before its length is read); otherwise `read_wide_filter` -> `HY090` on a
   negative length other than `SQL_NTS`.
8. **Environment.** Missing environment -> `SQL_ERROR`/`08001` (defensive).
9. **Begin the catalog call**: clear the prepared query, prior result, row
   count, and IRD (`stmt.begin_catalog_call()`).
10. **Request.** Send `GetSpecialColumnsRequest { connection_id,
    statement_id, identifier_type, catalog, schema, table, scope, nullable,
    max_rows: PAGE_SIZE }` through the existing `get_special_columns` frame; on
    success install `Result`/first `Page` (`install_catalog_result`); map a
    failure as in resolved decision 9.

The wide form forwards the decoded UTF-16 filters to the same UTF-8 protobuf
fields the ANSI form fills (`catalog`/`schema` optional, `table` required) and
the same `identifier_type`/`scope`/`nullable` numerics, so the backend's
literal-value semantics and the mock's `filtered_special_columns` are
unchanged.

### SQLSTATEs this slice can produce

- **Produced by `SQLSpecialColumnsW`:** `HY090` (a non-null name pointer with a
  negative length other than `SQL_NTS`), `HY009` (a null `TableName`), `HY097`
  (an invalid `IdentifierType`), `24000` (open cursor), and the inherited
  sidecar states `HY000`, `08S01` (plus a backend-supplied state such as
  `HYT00` in the `special-columns-fail` mock mode).
- **Return code only:** `SQL_INVALID_HANDLE` (null, wrong-type, stale/freed, or
  disconnected statement), with no diagnostic.
- **Defensive/inherited:** `08001` from the host's environment-unavailable
  mapping.
- **Not produced by the host's own validation (and not staged by the mock):**
  `01000`, `01004`, `40001`, `40003`, `HY001`, `HY008`, `HY010` (by this call;
  a following `SQLExecute` can be `HY010`), `HY013`, `HY098`, `HY099`,
  `HY117`, `HYC00`, `HYT01`, `IM001`, `IM017`, and `IM018` — no async, cancel,
  suspended-transaction, catalog-unsupported, or scope/nullability-validation
  path exists in this host-local/sidecar-backed slice, and the fixture never
  sets `SQL_ATTR_METADATA_ID` (the `SQL_TRUE` identifier path is the phase-5
  scenario, not a wide row here). A sidecar can still supply any of these in its operation reply and the
  host maps it through; `HYT00` is reachable through the `special-columns-fail`
  mode. `SQL_STILL_EXECUTING` (a return code, not a SQLSTATE) is never
  returned.

## Scenarios

No `ScenarioDefinition` is added: the sidecar channel already exists and is
captured through ANSI `SQLSpecialColumns` (`sql_special_columns_*`), and no SQL
Server capture exists for the wide entrypoint. Each row is a host/ABI test
scenario, classified for replay. All rows are exercised in
`sdk/abi-tests/tests/catalog.rs::special_columns_w_through_the_dll`.

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `special_columns_w_best_rowid_customers` | `SQL_BEST_ROWID`, null catalog/schema, `customers`, `SQL_SCOPE_CURROW`, `SQL_NO_NULLS` returns the eight reference columns and one row (`SCOPE` 0, `customer_id`, `DATA_TYPE` 4, `TYPE_NAME` `INTEGER`, `COLUMN_SIZE` 10, `BUFFER_LENGTH` 4, `DECIMAL_DIGITS` 0, `PSEUDO_COLUMN` 1), row count `-1`, and clear diagnostics. | none / portable | ABI 1 |
| `special_columns_w_matches_ansi` | The wide call installs the same eight columns and the same row as ANSI `SQLSpecialColumns`. | none / portable | ABI 2 |
| `special_columns_w_best_rowid_orders` | `orders` returns its primary-key column `order_id` with the same metadata. | none / portable | ABI 3 |
| `special_columns_w_rowver_empty` | `SQL_ROWVER` on `customers` is a successful eight-column, zero-row result; row count 0. | none / portable | ABI 4 |
| `special_columns_w_scope_transaction_empty` | `SQL_SCOPE_TRANSACTION` is a successful empty result (the mock only returns current-row rows). | none / portable | ABI 5 |
| `special_columns_w_scope_session_empty` | `SQL_SCOPE_SESSION` is a successful empty result. | none / portable | ABI 6 |
| `special_columns_w_nullable` | `SQL_NULLABLE` is accepted and returns the same non-null primary-key row; the mock ignores nullability in its filter. | none / portable | ABI 7 |
| `special_columns_w_length_counts_wchar_units` | `TableName` `customers` with `NameLength3` 9 selects the row, pinning `SQLWCHAR`-unit counting; a byte reading would consume `cust` and return zero rows. | none / portable | ABI 8 |
| `special_columns_w_literal_not_pattern` | `TableName` `c%` and `order_` match nothing, proving literal values rather than search patterns. | none / portable | ABI 9 |
| `special_columns_w_no_match` | An unknown table name is a successful eight-column, zero-row result with row count 0. | none / portable | ABI 10 |
| `special_columns_w_catalog_schema_forwarded` | Non-null catalog/schema filters (including `""`) are forwarded and match nothing in the sample; null is unconstrained. | none / portable | ABI 11 |
| `special_columns_w_empty_string_vs_null` | A null `TableName` is `HY009`; `""` is a literal empty name (zero rows); a null catalog/schema is unconstrained. | none / portable | ABI 12 |
| `special_columns_w_required_table_null` | A null `TableName` is `HY009`; the null check precedes its length read but follows the catalog/schema reads. | none / portable | ABI 13 |
| `special_columns_w_negative_name_length` | Each non-null name pointer with `-5` is `HY090`, installs nothing, and sends no request. | none / portable | ABI 14 |
| `special_columns_w_null_pointer_ignores_length` | A null catalog/schema with a negative length succeeds and is unconstrained; a null `TableName` with a negative length is `HY009`. | none / portable | ABI 15 |
| `special_columns_w_invalid_identifier_type` | `IdentifierType` 0 is `HY097`; the check precedes the filter reads (an invalid identifier with a null table is `HY097`, not `HY009`). | none / dm (reference-only; the DM produces `HY097`, mirrored by the host for direct FFI) | ABI 16 |
| `special_columns_w_cursor_state_precedes_filters` | An open cursor is `24000` even with a null table or a negative length, and the cursor is untouched. | none / portable | ABI 17 |
| `special_columns_w_clears_prepared_state` | A successful wide catalog call clears the prepared query, so the next `SQLExecute` is `HY010`. | none / portable | ABI 18 |
| `special_columns_w_forwards_get_special_columns` | A successful call sends one `request get_special_columns` frame; a `HY090`, `HY097`, or `HY009` call sends none. | none / portable | ABI 19 |
| `special_columns_w_sidecar_rejection` | A `special-columns-fail` rejection is mapped to its SQLSTATE (`HYT00`). | none / portable | ABI 20 |
| `special_columns_w_transport_failure` | A dead sidecar is `08S01`. | none / portable | ABI 21 |
| `special_columns_w_get_functions_id` | `SQLGetFunctions` reports id 52 supported for the ANSI/wide pair. | none / portable | ABI 22 |
| `special_columns_w_invalid_handles` | Null, wrong-type, freed, and post-disconnect statements are `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates invalid handles before the driver) | ABI 23 |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change.

## Expected outcomes

The setup connects with `DSN=mock`; the mock's sample catalog has one
`SQL_BEST_ROWID`/`SQL_SCOPE_CURROW` primary-key column per table
(`customers` -> `customer_id`, `orders` -> `order_id`), with NULL
`TABLE_CAT`/`TABLE_SCHEM`. The eight columns are `SCOPE`, `COLUMN_NAME`,
`DATA_TYPE`, `TYPE_NAME`, `COLUMN_SIZE`, `BUFFER_LENGTH`, `DECIMAL_DIGITS`,
`PSEUDO_COLUMN`. Rows are read with ANSI `SQLGetData` (`SQL_C_CHAR` for the
`SQL_WVARCHAR` text columns, `SQL_C_SLONG` for the numeric columns); NULL cells
report `SQL_NULL_DATA`.

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLSpecialColumnsW` | `SQL_BEST_ROWID`, null catalog/schema, `customers` `SQL_NTS`, `SQL_SCOPE_CURROW`, `SQL_NO_NULLS` | `SQL_SUCCESS` | — | 8 columns; 1 row: `SCOPE` 0, `customer_id`, `DATA_TYPE` 4, `INTEGER`, `COLUMN_SIZE` 10, `BUFFER_LENGTH` 4, `DECIMAL_DIGITS` 0, `PSEUDO_COLUMN` 1; row count `-1`; no diagnostic |
| `SQLSpecialColumns` (ANSI) | the same filters | `SQL_SUCCESS` | — | identical 8 columns and row |
| `SQLSpecialColumnsW` | `SQL_BEST_ROWID`, `orders` `SQL_NTS`, CURROW, NO_NULLS | `SQL_SUCCESS` | — | 1 row: `order_id` with the same metadata |
| `SQLSpecialColumnsW` | `SQL_ROWVER`, `customers`, CURROW, NO_NULLS | `SQL_SUCCESS` | — | 8 columns; 0 rows; row count 0 |
| `SQLSpecialColumnsW` | `SQL_BEST_ROWID`, `customers`, `SQL_SCOPE_TRANSACTION`, NO_NULLS | `SQL_SUCCESS` | — | 8 columns; 0 rows; row count 0 |
| `SQLSpecialColumnsW` | `SQL_BEST_ROWID`, `customers`, `SQL_SCOPE_SESSION`, NO_NULLS | `SQL_SUCCESS` | — | 8 columns; 0 rows; row count 0 |
| `SQLSpecialColumnsW` | `SQL_BEST_ROWID`, `customers`, CURROW, `SQL_NULLABLE` | `SQL_SUCCESS` | — | 1 row: `customer_id` (nullability is not observable in the mock) |
| `SQLSpecialColumnsW` | `SQL_BEST_ROWID`, `customers`, `NameLength3` 9, CURROW, NO_NULLS | `SQL_SUCCESS` | — | 1 row (WCHAR units; a byte reading would read `cust`, zero rows) |
| `SQLSpecialColumnsW` | `TableName` `c%`, `SQL_NTS` | `SQL_SUCCESS` | — | 8 columns; no rows; row count 0 (literal; a pattern reading would match `customers`) |
| `SQLSpecialColumnsW` | `TableName` `order_`, `SQL_NTS` | `SQL_SUCCESS` | — | no rows (literal `_`; a pattern reading would match `orders`) |
| `SQLSpecialColumnsW` | `TableName` `no_such_table_xyz`, `SQL_NTS` | `SQL_SUCCESS` | — | 8 columns; no rows; row count 0 |
| `SQLSpecialColumnsW` | `TableName` `""`, length 0 or `SQL_NTS` | `SQL_SUCCESS` | — | no rows |
| `SQLSpecialColumnsW` | `CatalogName` `flex_odbc_test` or `SchemaName` `dbo`, `SQL_NTS` | `SQL_SUCCESS` | — | no rows (the sample has no catalog/schema) |
| `SQLSpecialColumnsW` | `CatalogName` `""` or `SchemaName` `""`, length 0 | `SQL_SUCCESS` | — | no rows |
| `SQLSpecialColumnsW` | `TableName` null, catalog/schema null | `SQL_ERROR` | `HY009` | nothing installed; no `get_special_columns` frame |
| `SQLSpecialColumnsW` | `TableName` null, `NameLength3` -5 | `SQL_ERROR` | `HY009` | the null check precedes its length read |
| `SQLSpecialColumnsW` | `CatalogName` `"x"` with `-5`, `TableName` null | `SQL_ERROR` | `HY090` | the catalog read precedes the required-table check |
| `SQLSpecialColumnsW` | each non-null name pointer with `-5` | `SQL_ERROR` | `HY090` | nothing installed; no `get_special_columns` frame |
| `SQLSpecialColumnsW` | catalog/schema null with `-5`, `TableName` `customers` `SQL_NTS` | `SQL_SUCCESS` | — | 1 row (null ignores length) |
| `SQLSpecialColumnsW` | `IdentifierType` 0 or 3, valid table | `SQL_ERROR` | `HY097` | nothing installed; no `get_special_columns` frame |
| `SQLSpecialColumnsW` | `IdentifierType` 0, null table | `SQL_ERROR` | `HY097` | the identifier check precedes the filter reads |
| `SQLSpecialColumnsW` | open cursor, `TableName` null | `SQL_ERROR` | `24000` | open cursor untouched (gate precedes `HY009`) |
| `SQLSpecialColumnsW` | open cursor, `NameLength3` -5 | `SQL_ERROR` | `24000` | open cursor untouched (gate precedes `HY090`) |
| `SQLSpecialColumnsW` | after `SQLPrepare`, `TableName` `customers` | `SQL_SUCCESS` | — | catalog installed; prepared state cleared |
| `SQLExecute` | after the catalog call and `SQLCloseCursor` | `SQL_ERROR` | `HY010` | nothing executed |
| `SQLSpecialColumnsW` | `special-columns-fail`, state `HYT00` | `SQL_ERROR` | `HYT00` | mapped from the operation reply |
| `SQLSpecialColumnsW` | `die-after-connect` | `SQL_ERROR` | `08S01` | sidecar shut down |
| `SQLGetFunctions` | id 52 | `SQL_SUCCESS` | — | `SQL_TRUE` |
| `SQLSpecialColumnsW` | null / DBC-as-STMT / freed STMT / post-disconnect | `SQL_INVALID_HANDLE` | — | no diagnostic |

## Test plan

### `sdk/abi-tests/tests/catalog.rs::special_columns_w_through_the_dll`

Mirror `special_columns_through_the_dll` (line 3742) and
`statistics_w_through_the_dll` (line 10745): the same
`DriverConfigFixture::with_sidecar`, `mock_sidecar_path()`, `library()`, and
cleanup. Add:

- `type SpecialColumnsWFn = unsafe extern "system" fn(SqlHandle, i16, *mut u16,
  i16, *mut u16, i16, *mut u16, i16, i16, i16) -> SqlReturn;` beside
  `SpecialColumnsFn` (line 270) and resolve `b"SQLSpecialColumnsW\0"`.
- Reuse `wide(text) -> Vec<u16>` (line 974) and `diagnostic_state` (line
  986) with the existing ANSI `GetDiagRecFn`.
- Resolve the existing `AllocHandleFn`, `FreeHandleFn`, `SetEnvAttrFn`,
  `DriverConnectFn`, `DisconnectFn`, `SpecialColumnsFn` (ANSI),
  `NumResultColsFn`, `DescribeColFn`, `FetchFn`, `GetDataFn`, `CloseCursorFn`,
  `RowCountFn`, `ExecDirectFn`, `PrepareFn`, `ExecuteFn`, and `GetFunctionsFn`.
- Set `MOCK_SIDECAR_REPORT` to a file in the temp dir for the frame-count step;
  the mock logs only `request get_special_columns` (it never echoes the filter
  values).

Setup: allocate the ENV, set `SQL_ATTR_ODBC_VERSION` to 3, allocate the DBC,
`SQLDriverConnect` with `DSN=mock;` (`SQL_NTS` -3, 128-byte output), allocate
one STMT, and use `wide(...)` buffers for the filters. A helper reads one row
as `[Option<String>; 8]` with ANSI `SQLGetData` (`SQL_C_CHAR` for columns 2 and
4, `SQL_C_SLONG` for columns 1, 3, 5, 6, 7, and 8).

1. **`customers`.** `SQLSpecialColumnsW(stmt, SQL_BEST_ROWID, null, 0, null, 0,
   wide("customers"), -3, SQL_SCOPE_CURROW, SQL_NO_NULLS)` -> `SQL_SUCCESS`;
   `SQLNumResultCols` 8; `SQLDescribeCol` 1-8 reports `SCOPE`, `COLUMN_NAME`,
   `DATA_TYPE`, `TYPE_NAME`, `COLUMN_SIZE`, `BUFFER_LENGTH`, `DECIMAL_DIGITS`,
   `PSEUDO_COLUMN`; `SQLRowCount` `-1`; `SQLFetch` `SQL_SUCCESS` and the row
   helper reads `["0", "customer_id", "4", "INTEGER", "10", "4", "0", "1"]`;
   the next `SQLFetch` is `SQL_NO_DATA`; ANSI `SQLGetDiagRec(stmt, 1, ...)` is
   `SQL_NO_DATA` (diagnostics cleared); `SQLCloseCursor` `SQL_SUCCESS`.
2. **ANSI parity.** ANSI `SQLSpecialColumns(stmt, SQL_BEST_ROWID, null, 0, null,
   0, customers.as_mut_ptr(), -3, SQL_SCOPE_CURROW, SQL_NO_NULLS)` ->
   `SQL_SUCCESS`; read the same eight-column count and the same row; assert
   equality with step 1, then close.
3. **`orders`.** `TableName` `wide("orders")`, `SQL_NTS` -> `SQL_SUCCESS`; one
   row `["0", "order_id", "4", "INTEGER", "10", "4", "0", "1"]`; `SQLFetch`
   then `SQL_NO_DATA`; row count `-1`; close.
4. **`SQL_ROWVER`.** `SQL_ROWVER`, `wide("customers")`, `SQL_NTS` ->
   `SQL_SUCCESS`; `SQLNumResultCols` 8; `SQLFetch` `SQL_NO_DATA`; row count 0;
   close.
5. **`SQL_SCOPE_TRANSACTION`.** `SQL_SCOPE_TRANSACTION` -> `SQL_SUCCESS`; 8
   columns; `SQLFetch` `SQL_NO_DATA`; row count 0; close.
6. **`SQL_SCOPE_SESSION`.** `SQL_SCOPE_SESSION` -> `SQL_SUCCESS`; 8 columns;
   `SQLFetch` `SQL_NO_DATA`; row count 0; close.
7. **`SQL_NULLABLE`.** `SQL_NULLABLE` with `wide("customers")` ->
   `SQL_SUCCESS`; one row `customer_id`; close.
8. **WCHAR-unit length.** `TableName` = `wide("customers")`, `NameLength3`
   **9**, other filters null -> `SQL_SUCCESS`; exactly one row. A byte reading
   would have consumed four units (`cust`) and returned zero rows. Close.
9. **Literal, not a pattern.** `TableName` = `wide("c%")`, `SQL_NTS` ->
   `SQL_SUCCESS`; zero rows; row count 0. Then `TableName` = `wide("order_")`,
   `SQL_NTS` -> `SQL_SUCCESS`, zero rows. A search-pattern reading would have
   matched `customers` and `orders`. Close between calls.
10. **No match.** `TableName` = `wide("no_such_table_xyz")`, `SQL_NTS` ->
    `SQL_SUCCESS`; `SQLNumResultCols` 8; `SQLFetch` `SQL_NO_DATA`;
    `SQLRowCount` 0. Close.
11. **Empty string vs null.** In turn: `TableName` `wide("")` with
    `NameLength3` 0 -> `SQL_SUCCESS` and zero rows; `TableName` `wide("")` with
    `SQL_NTS` -> zero rows; each call closes its cursor. Then `TableName` null
    with the same `NameLength3` 0 -> `SQL_ERROR`, `diagnostic_state` `HY009`.
    Then all-null catalog/schema with `TableName` `customers` -> one row again
    (null is unconstrained); close so the statement is idle for step 13.
12. **Catalog/schema forwarded.** With `TableName` `customers`: `CatalogName`
    `wide("flex_odbc_test")` `SQL_NTS` -> `SQL_SUCCESS`, zero rows;
    `SchemaName` `wide("dbo")` `SQL_NTS` -> zero rows; `CatalogName` `wide("")`
    `NameLength1` 0 -> zero rows; `SchemaName` `wide("")` `NameLength2` 0 ->
    zero rows. Close between calls. Null catalog/schema returns the one row.
13. **Required `TableName`.** Null table with `NameLength3` 0 ->
    `SQL_ERROR`, `diagnostic_state` `HY009`; null table with `NameLength3`
    `-5` -> `SQL_ERROR`/`HY009` (the null check precedes the length read); a
    non-null catalog `wide("x")` with `-5` and a null table ->
    `SQL_ERROR`/`HY090` (the catalog read precedes the required check). The
    statement stays idle (`SQLNumResultCols` -> `SQL_ERROR`/`HY010`), proving
    nothing was installed. Capture the `request get_special_columns` line count
    before and after and assert it did not change.
14. **Negative lengths.** For catalog and schema in turn, pass `-5` with a
    non-null `wide("x")` pointer and `TableName` `customers` `SQL_NTS` ->
    `SQL_ERROR`, `diagnostic_state` `HY090`. Then catalog/schema null and
    `TableName` `wide("customers")` with `-5` -> `SQL_ERROR`/`HY090`. The
    statement stays idle, and no `get_special_columns` frame is added.
15. **Null pointer ignores the length.** Catalog and schema null with both
    `NameLength` set to `-5`, `TableName` `wide("customers")` `SQL_NTS` ->
    `SQL_SUCCESS` and one row; close. A null `TableName` with `-5` is `HY009`
    (step 13), proving the required check, not `HY090`.
16. **Invalid `IdentifierType`.** `IdentifierType` 0 with `wide("customers")`
    -> `SQL_ERROR`, `diagnostic_state` `HY097`; then `IdentifierType` 0 with a
    null table and `NameLength3` 0 -> `SQL_ERROR`/`HY097` (the identifier check
    precedes the filter reads). The statement stays idle, and no
    `get_special_columns` frame is added.
17. **Cursor state precedes the filters.** ANSI `SQLExecDirect` a two-column
    select (`select customer_id, name from customers`, `SQL_NTS`) ->
    `SQL_SUCCESS` (cursor open, nothing fetched); `SQLSpecialColumnsW` with a
    null table and `NameLength3` 0 -> `SQL_ERROR`, `diagnostic_state` `24000`;
    repeat with `TableName` `wide("customers")` and `NameLength3` `-5` ->
    `SQL_ERROR`/`24000`; `SQLNumResultCols` still 2 (the cursor is untouched).
    `SQLCloseCursor` -> `SQL_SUCCESS`.
18. **Prepared state cleared.** ANSI `SQLPrepare` the same select (`SQL_NTS`)
    -> `SQL_SUCCESS`; `SQLSpecialColumnsW` with `TableName` `customers` ->
    `SQL_SUCCESS`; `SQLCloseCursor` -> `SQL_SUCCESS`; `SQLExecute` ->
    `SQL_ERROR`, `diagnostic_state` `HY010`.
19. **Frames.** With `MOCK_SIDECAR_REPORT` set, count lines equal to
    `"request get_special_columns"` before and after a successful wide call
    (+1), after a `-5` table length call (+0), after an invalid-identifier call
    (+0), and after a null-table call (+0). The mock does not echo the filter
    arguments; steps 1-12 are what prove the decoded filters reached the
    backend.
20. **Sidecar rejection.** Set `MOCK_SIDECAR_MODE=special-columns-fail` and
    `MOCK_SIDECAR_SQLSTATE=HYT00` **before** allocating a second ENV (the mock
    reads its mode at process start), connect a second DBC, allocate a second
    STMT, and call `SQLSpecialColumnsW` with `TableName` `customers` ->
    `SQL_ERROR`, `diagnostic_state` `HYT00`. Free the second STMT/DBC/ENV and
    remove the two variables.
21. **Transport failure.** Set `MOCK_SIDECAR_MODE=die-after-connect`, allocate
    a third ENV, connect, allocate a STMT, and call -> `SQL_ERROR`,
    `diagnostic_state` `08S01`. Free the handles and remove the variable.
22. **Function id.** ANSI `SQLGetFunctions(dbc, 52, &mut supported)` ->
    `SQL_SUCCESS`, `supported == SQL_TRUE`; the id is shared by both symbols
    and the bitmap is unchanged.
23. **Invalid handles.** `SQLSpecialColumnsW(null, ...)` ->
    `SQL_INVALID_HANDLE`; `SQLSpecialColumnsW(dbc, ...)` (a DBC token passed as
    a statement handle) -> `SQL_INVALID_HANDLE`; allocate a second STMT,
    `SQLFreeHandle(STMT, ...)` -> `SQL_SUCCESS`, then call ->
    `SQL_INVALID_HANDLE`; finally `SQLDisconnect` the DBC and call on the
    still-live first STMT -> `SQL_INVALID_HANDLE`. No diagnostic is posted;
    these handles are invalid, so `SQLGetDiagRec` cannot be used to read one.

Cleanup: step 23 frees its throwaway statement before the disconnect and then
invalidates the first statement with `SQLDisconnect`, so the first statement is
not freed afterwards; free the DBC and ENV under the lock and remove
`MOCK_SIDECAR_REPORT`, `MOCK_SIDECAR_MODE`, and `MOCK_SIDECAR_SQLSTATE` through
the `EnvGuard`.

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

- `sdk/abi-tests/tests/catalog.rs::special_columns_through_the_dll` (line
  10540: the eight-column catalog, the `customers`/`orders` primary keys, the
  `SQL_ROWVER` empty cursor, the missing-table empty cursor, `HY097`, `HY009`,
  `HY090`, the open-cursor `24000` gate, prepared-state clearing, the
  `SQL_API_SQLSPECIALCOLUMNS` (52) answer, and the invalid handles through the
  DLL).
- The ANSI channel has no separate SDK conformance test file: its coverage is
  the ABI test above plus the capture/replay tier below (the same eight-column
  catalog, both tables, `SQL_ROWVER`, the scope/nullable options,
  catalog/schema filters, null vs empty, `HY097`/`HY009`/`HY090`, `24000`, the
  prepared-state `HY010`, the `special-columns-fail` mapping, and the invalid
  handles). The wide form adds no capture, so its coverage is the ABI test
  only.
- Captured replay scenarios (unchanged): `sql_special_columns_best_rowid_customers`,
  `sql_special_columns_best_rowid_orders`, `sql_special_columns_rowver`,
  `sql_special_columns_nullable`, `sql_special_columns_scope_transaction`,
  `sql_special_columns_scope_session`, `sql_special_columns_catalog`,
  `sql_special_columns_catalog_no_match`, `sql_special_columns_schema`,
  `sql_special_columns_schema_no_match`, `sql_special_columns_null_vs_empty_names`,
  `sql_special_columns_no_match`, `sql_special_columns_table_percent_literal`,
  `sql_special_columns_table_underscore_literal`,
  `sql_special_columns_open_cursor`, `sql_special_columns_after_prepare`,
  `sql_special_columns_then_metadata`, `sql_special_columns_then_fetch`,
  `sql_special_columns_after_disconnect`, plus the `dm` scenarios
  `sql_special_columns_invalid_identifier_type`,
  `sql_special_columns_invalid_scope`, `sql_special_columns_invalid_nullable`,
  `sql_special_columns_negative_length`, `sql_special_columns_null_table`,
  `sql_special_columns_null_handle`, and `sql_special_columns_stale_handle`.

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, `SUPPORTED_CALLS`,
  and `KNOWN_CALLS` are unchanged; the replay runner keeps driving ANSI
  `SQLSpecialColumns` only (its `"SQLSpecialColumns"` mapping stays as it is).
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). The
  `replayable_scenarios_are_the_expected_set` list is unchanged; it already
  contains the nineteen `sql_special_columns_*` flex/portable scenarios.
- Every existing `sql_special_columns_*` scenario keeps its outcome: the
  nineteen flex/portable ones replay green; the seven `dm` ones
  (`invalid_identifier_type`, `invalid_scope`, `invalid_nullable`,
  `negative_length`, `null_table`, `null_handle`, `stale_handle`) are never
  replayed. `SQLSpecialColumnsW` does not touch the capture or the ANSI result.
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `set_env_attr_invalid_attribute`, `connect_empty_connection_string`, and
  `diag_rec_iteration` are unchanged.
- The Power BI Import fixture does not probe `SQLSpecialColumnsW` (there is no
  `knownMissingFunctions` entry), so this change adds nothing to that fixture's
  replay set.
- Assertions: direct `assert_eq!` in the ABI test for the return code, the
  `SQLNumResultCols`/`SQLDescribeCol`/`SQLFetch`/`SQLGetData`/`SQLRowCount`
  result shape, the `SQLGetFunctions` answer, and untouched state;
  `diagnostic_state` for `HY009`, `HY090`, `HY097`, `24000`, `HY010`, `HYT00`,
  and `08S01`. No `step_matches` changes.

Per-scenario replay outcome (no capture scenario is added):

| Scenario | Oracle | Replay / portability |
|---|---|---|
| `special_columns_w_best_rowid_customers` | ABI 1 | no replay (reference-derived ABI) |
| `special_columns_w_matches_ansi` | ABI 2 | no replay |
| `special_columns_w_best_rowid_orders` | ABI 3 | no replay |
| `special_columns_w_rowver_empty` | ABI 4 | no replay |
| `special_columns_w_scope_transaction_empty` | ABI 5 | no replay |
| `special_columns_w_scope_session_empty` | ABI 6 | no replay |
| `special_columns_w_nullable` | ABI 7 | no replay |
| `special_columns_w_length_counts_wchar_units` | ABI 8 | no replay |
| `special_columns_w_literal_not_pattern` | ABI 9 | no replay |
| `special_columns_w_no_match` | ABI 10 | no replay |
| `special_columns_w_catalog_schema_forwarded` | ABI 11 | no replay |
| `special_columns_w_empty_string_vs_null` | ABI 12 | no replay |
| `special_columns_w_required_table_null` | ABI 13 | no replay |
| `special_columns_w_negative_name_length` | ABI 14 | no replay |
| `special_columns_w_null_pointer_ignores_length` | ABI 15 | no replay |
| `special_columns_w_invalid_identifier_type` | ABI 16 | no replay (dm reference-only) |
| `special_columns_w_cursor_state_precedes_filters` | ABI 17 | no replay |
| `special_columns_w_clears_prepared_state` | ABI 18 | no replay |
| `special_columns_w_forwards_get_special_columns` | ABI 19 | no replay |
| `special_columns_w_sidecar_rejection` | ABI 20 | no replay |
| `special_columns_w_transport_failure` | ABI 21 | no replay |
| `special_columns_w_get_functions_id` | ABI 22 | no replay |
| `special_columns_w_invalid_handles` | ABI 23 | no replay (dm reference-only) |

## Shared-file updates (coder)

Numbers recomputed from the tree on this branch; do not copy them from the
brief. The tree currently has **85** exports in
`sdk/abi-tests/exported-symbols.txt` (29 of them wide); after
`SQLSpecialColumnsW` it is **86** exports (30 wide). `README.md` (line 17) was
updated to 85/29 by the ANSI PR; `docs/archive/roadmap.md` (line 11),
`docs/developer/odbc-support.md` (line 4), `docs/developer/conformance-matrix.md` (line 1),
`docs/handoff.md` (line 29), and `DEVELOPMENT.md` (line 267) still say 84
because the ANSI `SQLSpecialColumns` landed without its doc row and count;
this PR corrects them while adding the wide form.

- `sdk/abi-tests/exported-symbols.txt`: add `SQLSpecialColumnsW` immediately
  after `SQLSpecialColumns` (line 74); the file is the single export list, so
  `exports_all_entrypoints`, `exports_match_the_checked_in_list`, and
  `scripts/test.ps1` (line 135) pick it up with no other change.
- `sdk/abi-tests/tests/catalog.rs`: add `SpecialColumnsWFn` beside
  `SpecialColumnsFn` and `special_columns_w_through_the_dll`. There is no
  inline `EXPORTED` array; the test reads `exported-symbols.txt` through
  `EXPORTED_SYMBOLS`.
- `scripts/test.ps1`: **no change**; it reads the shared export list.
- `README.md`: line 17 "85 exported entrypoints ... 29 wide `SQL...W` forms"
  -> 86 and 30.
- `docs/developer/conformance-matrix.md`: title "the 84 exports" -> "the 86 exports"
  (line 1); the function table jumps from `SQLForeignKeysW` (line 86) to
  `SQLStatistics` (line 87), so add a `SQLSpecialColumns` row before
  `SQLStatistics` and a `SQLSpecialColumnsW` row after it (the ANSI row was
  missed by PR #237),
  describing UTF-16LE filters, `SQLWCHAR`-counted `NameLength1..3`, literal
  names, a null `TableName` as `HY009`, a null catalog/schema as the
  unconstrained filter, a negative length other than `SQL_NTS` as `HY090`, an
  invalid `IdentifierType` as `HY097`, the open-cursor `24000` gate before the
  identifier check and the filter reads, the identical eight-column result set,
  and the inherited `HYT00`/`HY000`/`08S01` mapping; reference-derived, ABI
  `special_columns_w_through_the_dll`. Extend the no-capture note (lines
  138-166) from twenty-nine to thirty wide entrypoints and name
  `SQLSpecialColumnsW`; add it to the `SQLWCHAR`-unit list (the paragraph at
  lines 156-160).
- `docs/handoff.md`: "84 exports" -> 86 (line 29); add `SQLSpecialColumns` and
  `SQLSpecialColumnsW` to the surface list (line 33) and to the wide list
  (line 38); change "twenty-nine Phase 5 wide entrypoints" to thirty (line 40)
  and add `SQLSpecialColumnsW` to that list (lines 40-45). The replay counts
  are unchanged.
- `DEVELOPMENT.md`: "the 84 exports" -> 86 (line 267); add
  `SQLSpecialColumns`/`SQLSpecialColumnsW` to the statement-scoped entrypoint
  list (lines 117-128) and to the catalog paragraph (lines 139-148), and add
  `special_columns_catalog*` to the sample model list (line 145-148). The ABI
  test row says 60 (line 227) but the tree already has 89 `#[test]` functions
  across the ABI test files; correct it to 90 after the wide test.
- `docs/archive/roadmap.md`: "The DLL exports 84 entrypoints" -> 86 (line 11); Phase 5
  ledger line (line 774) — add `SQLSpecialColumns` and `SQLSpecialColumnsW` to
  the landed ANSI/wide lists.
- `docs/developer/odbc-support.md`: line 4 "exports 84 entrypoints" -> 86; line 87 —
  change `SQLSpecialColumns` to `SQLSpecialColumns`, `SQLSpecialColumnsW` and
  note UTF-16LE filters with `SQLWCHAR`-counted lengths.
- `sdk/src/odbc/ffi/mod.rs`: add `SQLSpecialColumnsW` to the `statement`
  re-export list beside `SQLSpecialColumns` (line 47).
- `sdk/src/odbc/functions.rs`: **no change.** `SQL_API_SQLSPECIALCOLUMNS` (52)
  covers both symbols and is already `true` (line 115).
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 58)`. Update the comment (lines 157-161) to "86
  exported symbols over 56 supported ids (the thirty W symbols share ids 6, 7,
  8, 11, 17, 19, 21, 40, 41, 45, 47, 52, 53, 54, 56, 60, 62, 65, 66, 67, 70,
  1007, 1008, 1009, 1010, 1011, 1014, 1016, 1017, and 1020)".
- `sdk/src/odbc/ffi/statement.rs`: add `SQLSpecialColumnsW` beside the ANSI
  entrypoint under `guard_with_handle` + the same
  handle/connection/cursor/identifier/filter order. Prefer factoring the shared
  flow out of `special_columns` the way `statistics(...)` serves both forms,
  with a `wide` flag selecting `read_wide_filter`; keep the `IdentifierType`
  check before the catalog/schema reads, the catalog/schema reads before the
  `TableName` null check, and the null check before the table length read.
  Reuse `SpecialColumnFilters`, the existing `get_special_columns` request,
  `begin_catalog_call`, and `install_catalog_result`. `IdentifierType`, `Scope`,
  and `Nullable` stay `SQLSMALLINT` and are forwarded verbatim. No protocol
  change.
- The mock and the CSV samples: **no change.** They already answer
  `get_special_columns` and expose the sample primary-key rows; the width is a
  host-boundary concern only.
- `.claude/rules/odbc-behavior.md` and `.claude/rules/wire-protocol.md`:
  **architect-owned.** The `SQLSpecialColumns` bullet is missing/stale and the
  wide count/list is stale; the wide slice does not make writes under
  `.claude/` a coder task. When permitted, add `SQLSpecialColumnsW` (UTF-16LE
  filters, `SQLWCHAR`-counted `NameLength1..3`, literal names, null `TableName`
  `HY009`, null catalog/schema unconstrained, negative other than `SQL_NTS`
  `HY090`, invalid `IdentifierType` `HY097`, open-cursor gate first, the
  eight-column result set) and the wide count/list; `get_special_columns`
  belongs in the wire-protocol envelope list.

## Conflicts / pending

- **No SQL Server capture exists** for `SQLSpecialColumnsW`; the ANSI
  `sql_special_columns_*` captures and the direct-FFI ABI test are the only
  oracle. The SQL Server ANSI driver exports no W entrypoint and CI has no SQL
  Server, so no capture is possible for the wide form; the capture-based replay
  set is unchanged.
- **The task's `sqlspecialcolumnsw-function` URL is HTTP 404.** Microsoft
  documents the function once on the ANSI page; the W boundary is defined by
  the Unicode Function Arguments page. This is a documentation-availability
  issue, not a reference/capture conflict.
- **This PR closes the stale-count/list part of the open `docs/archive/deferred.md`
  entry "2026-12-08 — Review fallout: stale export counts/lists and the
  untested mock failure mode" (line 2955).** The sweep above corrects
  `README.md`, `docs/archive/roadmap.md`, `docs/developer/odbc-support.md`,
  `docs/developer/conformance-matrix.md`, `docs/handoff.md`, and `DEVELOPMENT.md`, and
  the ANSI rows/lists are added at the same time. ABI test step 20 also
  exercises the mock's `special-columns-fail` mode through the DLL, covering
  the entry's operation-reply mapping gap at the ABI tier. The
  reviewer/architect updates `deferred.md`; this spec does not edit it.
- **The function page is silent on the null-pointer rule for
  `CatalogName`/`SchemaName`.** The Arguments section states only the
  empty-string semantics and the metadata-id behavior; the landed ANSI host
  (`read_filter`) defines a null catalog/schema as the unconstrained filter.
  The wide form mirrors ANSI; this is a documented reference gap, not a capture
  conflict.
- **`HY009` and `HY097` are host-produced for direct FFI.** The reference marks
  the `TableName` null row and `HY097` as (DM), and the phase-5 capture shows
  the Driver Manager producing them; the direct-FFI wide test calls the DLL, so
  the host produces the same `SQL_ERROR`/`HY009` and `SQL_ERROR`/`HY097` (the
  same producer difference already documented for `HY090`). The
  `SQL_ATTR_METADATA_ID == SQL_TRUE` null catalog/schema `HY009` paths are
  reference-derived phase-5 scenarios (the attribute is implemented; this wide
  fixture leaves it at the `SQL_FALSE` default).
- **`HY098`/`HY099` are not produced by this host.** The ANSI host forwards
  `Scope`/`Nullable` verbatim and validates neither; the wide form mirrors it.
  Both SQLSTATEs are (DM), so a direct-FFI call with an out-of-range option is
  not rejected. This is an inherited ANSI gap, not pinned by a scenario; a
  host-side validation change would be a separate ANSI+wide slice.
- **`Nullable` is not observable in the mock.** `filtered_special_columns`
  uses `IdentifierType`, `Scope`, catalog, schema, and table only; the
  `SQL_NULLABLE` step proves the alternate value is accepted and forwarded
  without rejection, but the mock cannot show it changed the result.
- **Catalog/schema matching is backend-owned, and the mock models the sample's
  catalog/schema as NULL.** Any non-null `CatalogName`/`SchemaName` filter
  (literal or `""`) yields zero rows; the reference's "`""` denotes tables
  without a catalog/schema" is not positively staged, matching the
  `SQLTablesW`/`SQLColumnsW`/`SQLPrimaryKeysW`/`SQLForeignKeysW`/`SQLStatisticsW`
  precedent.
- **The mock cannot echo catalog filter arguments or the numeric options.**
  `MOCK_SIDECAR_REPORT` logs only `request get_special_columns`, so no ABI step
  asserts the forwarded string bytes or the `Scope`/`Nullable` values. The
  literal, empty/null, catalog/schema, identifier, scope, and unit-count steps
  prove the decoded arguments reached the backend through their result sets.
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
- **Captured rows are not portable.** SQL Server returns its own column names,
  type names, sizes, and pseudo-column codes. The ABI test pins only the mock's
  sample catalog row; no capture value is matched.
