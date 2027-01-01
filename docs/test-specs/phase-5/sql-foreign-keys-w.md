# SQLForeignKeysW (Phase 5)

## Reference

- [SQLForeignKeys function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlforeignkeys-function?view=sql-server-ver17)
  (fetched 2026-12-05; source of the digest: the Summary, the Syntax block,
  all twelve Arguments paragraphs, the Returns line, the complete
  Diagnostics/SQLSTATE table, and the Comments on the three modes, the
  per-mode ordering, and the fourteen result columns)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  (fetched 2026-12-05; states count-of-characters vs count-of-bytes, defines
  count-of-characters as WCHAR (16-bit words) for Unicode functions, and lists
  `SQLForeignKeys` among the functions with ANSI and W versions)
- Windows SDK `um/sql.h` (10.0.26100.0) for `SQLWCHAR`, `SQLSMALLINT`,
  `SQLRETURN`, and `SQL_NTS`; `um/sqlext.h` for catalog SQLSTATEs.

This is a **reference-derived spec**. There is no SQL Server capture for the
wide entrypoint (the SQL Server ANSI driver exports no W entrypoint, and
`SQLForeignKeysW` is in the Power BI Import fixture's `knownMissingFunctions`),
so no `ScenarioDefinition` is added and
`test-data/expected/function-baselines.json`, `REQUIRED_SCENARIOS`, and
`test-data/expected/*` are unchanged. The precedents are
`docs/test-specs/phase-5/sql-foreign-keys.md` (the landed ANSI behavior this
form mirrors), `docs/test-specs/phase-5/sql-primary-keys-w.md` (the closest
wide catalog entrypoint and the spec shape), and
`docs/test-specs/phase-5/sql-tables-w.md` / `sql-columns-w.md`
(`read_wide_filter`, `SQLWCHAR`-counted `NameLength`, null vs empty, the
open-cursor gate). The test of record is the direct-FFI ABI test
`foreign_keys_w_through_the_dll`; the capture-based replay set is unchanged.

The target is `SQLForeignKeysW` only. The ANSI `SQLForeignKeys` is landed on
`main` (PR #118; `sdk/src/odbc/ffi/statement.rs`, shared body at line 2562,
export at line 2698) and is the behavioral template: it validates the handle and connection,
runs the open-cursor gate, reads the six literal filters, rejects two null
table names with `HY009`, forwards them in a `get_foreign_keys` request, and
installs the reply's fourteen-column `Result` and first `Page`. The wide form
changes only the boundary: the six name pointers are `SQLWCHAR *` (UTF-16LE)
and `NameLength1..6` count `SQLWCHAR` (16-bit) units. No protocol frame is
added (`get_foreign_keys = 28` is reused) and the sidecar is unaware of the
width.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Summary

**SQLForeignKeys** can return:

- A list of foreign keys in the specified table (columns in the specified table that refer to primary keys in other tables).
- A list of foreign keys in other tables that refer to the primary key in the specified table.

The driver returns each list as a result set on the specified statement.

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

The wide form `SQLForeignKeysW` substitutes `SQLWCHAR *` for each of the six
name pointers; the six `NameLength` arguments stay `SQLSMALLINT` and count
`SQLWCHAR` units (see "Unicode argument units").

### Arguments

*StatementHandle* [Input] Statement handle.

*PKCatalogName* [Input] Primary key table catalog name. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, an empty string ("") denotes those tables that do not have catalogs. *PKCatalogName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE, *PKCatalogName* is treated as an identifier and its case is not significant. If it is SQL_FALSE, *PKCatalogName* is an ordinary argument; it is treated literally, and its case is significant. For more information, see [Arguments in Catalog Functions](../develop-app/arguments-in-catalog-functions).

*NameLength1* [Input] Length of \**PKCatalogName*, in characters.

*PKSchemaName* [Input] Primary key table schema name. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, an empty string ("") denotes those tables that do not have schemas. *PKSchemaName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE, *PKSchemaName* is treated as an identifier and its case is not significant. If it is SQL_FALSE, *PKSchemaName* is an ordinary argument; it is treated literally, and its case is significant.

*NameLength2* [Input] Length of \**PKSchemaName*, in characters.

*PKTableName* [Input] Primary key table name. *PKTableName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE, *PKTableName* is treated as an identifier and its case is not significant. If it is SQL_FALSE, *PKTableName* is an ordinary argument; it is treated literally, and its case is significant.

*NameLength3* [Input] Length of \**PKTableName*, in characters.

*FKCatalogName* [Input] Foreign key table catalog name. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, an empty string ("") denotes those tables that do not have catalogs. *FKCatalogName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE, *FKCatalogName* is treated as an identifier and its case is not significant. If it is SQL_FALSE, *FKCatalogName* is an ordinary argument; it is treated literally, and its case is significant. For more information, see [Arguments in Catalog Functions](../develop-app/arguments-in-catalog-functions).

*NameLength4* [Input] Length of \**FKCatalogName*, in characters.

*FKSchemaName* [Input] Foreign key table schema name. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, an empty string ("") denotes those tables that do not have schemas. *FKSchemaName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE, *FKSchemaName* is treated as an identifier and its case is not significant. If it is SQL_FALSE, *FKSchemaName* is an ordinary argument; it is treated literally, and its case is significant.

*NameLength5* [Input] Length of \**FKSchemaName*, in characters.

*FKTableName* [Input] Foreign key table name. *FKTableName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE, *FKTableName* is treated as an identifier and its case is not significant. If it is SQL_FALSE, *FKTableName* is an ordinary argument; it is treated literally, and its case is significant.

*NameLength6* [Input] Length of \**FKTableName*, in characters.

### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLSTATE (Diagnostics)

When **SQLForeignKeys** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The following table lists the SQLSTATE values typically returned by **SQLForeignKeys** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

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
| HY090 | Invalid string or buffer length | (DM) The value of one of the name length arguments was less than 0 but not equal to SQL_NTS. |
|  |  | The value of one of the name length arguments exceeded the maximum length value for the corresponding name. (See "Comments.") |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A catalog name was specified, and the driver or data source does not support catalogs. A schema name was specified, and the driver or data source does not support schemas. |
|  |  | The combination of the current settings of the SQL_ATTR_CONCURRENCY and SQL_ATTR_CURSOR_TYPE statement attributes was not supported by the driver or data source. The SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_VARIABLE, and the SQL_ATTR_CURSOR_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL_ATTR_QUERY_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

The two `HY090` rows share one SQLSTATE (the second row has no separate
SQLSTATE cell), as do the two `HYC00` rows. All are `SQL_ERROR`.

### Comments (modes, ordering, result set)

If \**PKTableName* contains a table name, **SQLForeignKeys** returns a result set that contains the primary key of the specified table and all the foreign keys that refer to it. The list of foreign keys in other tables does not include foreign keys that point to unique constraints in the specified table.

If \**FKTableName* contains a table name, **SQLForeignKeys** returns a result set that contains all the foreign keys in the specified table that point to primary keys in other tables, and the primary keys in the other tables to which they refer. The list of foreign keys in the specified table does not contain foreign keys that refer to unique constraints in other tables.

If both \**PKTableName* and \**FKTableName* contain table names, **SQLForeignKeys** returns the foreign keys in the table specified in \**FKTableName* that refer to the primary key of the table specified in \**PKTableName*. This should be one key at most.

**SQLForeignKeys** returns results as a standard result set. If the foreign keys associated with a primary key are requested, the result set is ordered by FKTABLE_CAT, FKTABLE_SCHEM, FKTABLE_NAME, and KEY_SEQ. If the primary keys associated with a foreign key are requested, the result set is ordered by PKTABLE_CAT, PKTABLE_SCHEM, PKTABLE_NAME, and KEY_SEQ. The following table lists the columns in the result set.

The lengths of VARCHAR columns are not shown in the table; the actual lengths depend on the data source. To determine the actual lengths of the PKTABLE_CAT or FKTABLE_CAT, PKTABLE_SCHEM or FKTABLE_SCHEM, PKTABLE_NAME or FKTABLE_NAME, and PKCOLUMN_NAME or FKCOLUMN_NAME columns, an application can call **SQLGetInfo** with the SQL_MAX_CATALOG_NAME_LEN, SQL_MAX_SCHEMA_NAME_LEN, SQL_MAX_TABLE_NAME_LEN, and SQL_MAX_COLUMN_NAME_LEN options.

The following columns have been renamed for ODBC 3*.x.* The column name changes do not affect backward compatibility because applications bind by column number.

| ODBC 2.0 column | ODBC 3*.x* column |
| --- | --- |
| PKTABLE_QUALIFIER | PKTABLE_CAT |
| PKTABLE_OWNER | PKTABLE_SCHEM |
| FKTABLE_QUALIFIER | FK_TABLE_CAT |
| FKTABLE_OWNER | FKTABLE_SCHEM |

The following table lists the columns in the result set. Additional columns beyond column 14 (REMARKS) can be defined by the driver. An application should gain access to driver-specific columns by counting down from the end of the result set instead of specifying an explicit ordinal position. For more information, see [Data Returned by Catalog Functions](../develop-app/data-returned-by-catalog-functions).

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

### Argument rules (from Arguments and Comments)

- **All six names are literal values, not search patterns.** `PKCatalogName`,
  `PKSchemaName`, `PKTableName`, `FKCatalogName`, `FKSchemaName`, and
  `FKTableName` each "cannot contain a string search pattern." `%` and `_`
  match themselves.
- **Empty string for catalog/schema.** "an empty string ("") denotes those
  tables that do not have catalogs" (the catalog paragraphs) and the analogous
  sentence for the schema paragraphs.
- **`SQL_ATTR_METADATA_ID` is implemented** at statement and connection scope
  (phase 5; `docs/test-specs/phase-5/sql-attributes.md`), default `SQL_FALSE`.
  "If it is SQL_FALSE, *PKCatalogName* is an ordinary argument; it is treated
  literally, and its case is significant" (the same for all six names). Under
  effective `SQL_TRUE` (resolved by the sidecar: statement setting, else
  connection setting, else `SQL_FALSE`) all six are identifiers and any null
  pointer is `HY009`.
- **Both table names are required.** The `HY009` row: "(DM) The arguments
  *PKTableName* and *FKTableName* were both null pointers." A single null table
  selects one of the first two modes; Comments: "If both ... This should be one
  key at most."
- **Negative name length.** The `HY090` row: "(DM) The value of one of the
  name length arguments was less than 0 but not equal to SQL_NTS." A null name
  pointer ignores its length.
- **Result-set order.** "If the foreign keys associated with a primary key are
  requested, the result set is ordered by FKTABLE_CAT, FKTABLE_SCHEM,
  FKTABLE_NAME, and KEY_SEQ. If the primary keys associated with a foreign key
  are requested, the result set is ordered by PKTABLE_CAT, PKTABLE_SCHEM,
  PKTABLE_NAME, and KEY_SEQ."
- **Result columns.** "Additional columns beyond column 14 (REMARKS) can be
  defined by the driver. An application should gain access to driver-specific
  columns by counting down from the end of the result set instead of
  specifying an explicit ordinal position." The fourteen columns are
  `PKTABLE_CAT`, `PKTABLE_SCHEM`, `PKTABLE_NAME`, `PKCOLUMN_NAME`,
  `FKTABLE_CAT`, `FKTABLE_SCHEM`, `FKTABLE_NAME`, `FKCOLUMN_NAME`, `KEY_SEQ`,
  `UPDATE_RULE`, `DELETE_RULE`, `FK_NAME`, `PK_NAME`, `DEFERRABILITY`, in that
  order.
- **Column lengths.** The catalog/schema/table/column lengths come from
  `SQL_MAX_CATALOG_NAME_LEN`, `SQL_MAX_SCHEMA_NAME_LEN`,
  `SQL_MAX_TABLE_NAME_LEN`, and `SQL_MAX_COLUMN_NAME_LEN`; the host installs
  the backend's metadata unchanged.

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

`SQLForeignKeys` is in that page's list of functions that support both Unicode
(W) and ANSI (A) versions: "**... SQLExecDirect** **SQLForeignKeys**
**SQLGetConnectAttr** ...".

## Resolved decisions

These decisions are reference-derived (there is no capture for the wide
entrypoint) and follow the landed ANSI behavior unless the boundary differs.

### 1. `NameLength1..6` count `SQLWCHAR` units (16-bit words), not bytes

The function page defines each as "Length of \**PKCatalogName*/..., in
characters." The Unicode page says that for "Unicode functions that always
return or take strings or length arguments, the arguments are passed as
count-of-characters", and that "Count-of-characters refers to ... the number of
WCHAR (16-bit words) for UNICODE functions." `SQLForeignKeysW` takes only
string/length arguments (there is no server length information and no opaque
transfer-size argument), so it is not the `SQLGetInfoW` count-of-bytes
exception. Therefore:

- Each `NameLengthN` is the `SQLWCHAR` count of the corresponding buffer,
  including or excluding the NUL as the application chooses (a positive length
  selects that many units; `SQL_NTS` scans to the NUL).
- A non-BMP character is a surrogate pair and counts as two units.
- The ANSI form counts bytes in the active code page (its `SQLCHAR` length).

Consequence for the ABI test: `PKTableName` `customers` with `NameLength3 == 9`
selects the sample pair's one row. Had the length been interpreted as bytes,
only the first four units (`cust`) would have been read (an unknown table, zero
rows). The literal `c%` probe cannot pin the unit count here (both `c` and `c%`
are literal and match nothing), so the explicit nine-unit name is the decisive
probe; `FKTableName` `orders` with `NameLength6 == 6` is the second.

### 2. `SQL_NTS` and negative lengths

- `SQL_NTS` (-3) scans to the first NUL unit, bounded by the host's
  `MAX_STRING_UNITS` (524,288 units).
- Any other negative length is `SQL_ERROR`/`HY090` ("(DM) The value of one of
  the name length arguments was less than 0 but not equal to SQL_NTS"), for a
  non-null name pointer. The wide form reuses
  `statement.rs::read_wide_filter` -> `strings.rs::read_wide_string`, mirroring
  the ANSI host's `read_filter` path.
- A positive length, including 0, selects exactly that many units without
  scanning.
- `NameLength` is `SQLSMALLINT`, so its largest positive value (32,767) is below
  the host's 524,288-unit cap; the reference's second `HY090` row ("exceeded the
  maximum length") is **unreachable** through this ABI and is not tested. The
  ANSI form has the same property.

### 3. Null pointer vs empty string, and the two required table names

The ANSI host's `read_filter` checks the pointer first:

```rust
if pointer.is_null() {
    return Ok(None);
}
```

so **a null `PKCatalogName`/`PKSchemaName`/`FKCatalogName`/`FKSchemaName`/
`PKTableName`/`FKTableName` pointer ignores its `NameLength` entirely**,
including a negative value. A non-null pointer is read with its length: a
positive 0 or an `SQL_NTS` on an empty buffer yields the empty string.

The two table names are mode selectors, not required arguments individually:
at least one must be non-null. A null table pointer is `None` (that side
unconstrained); both null is `SQL_ERROR`/`HY009`. Semantics in the mock sample
catalog:

- `PKTableName` `customers`, FK side null -> the one sample pair row.
- `FKTableName` `orders`, PK side null -> the one sample pair row.
- Both names -> the one sample pair row.
- An empty table name (`""`, length 0 or `SQL_NTS`) -> a literal empty name, so
  zero rows.
- `PKCatalogName`/`PKSchemaName`/`FKCatalogName`/`FKSchemaName` empty -> the
  mock models the sample's catalog and schema as NULL, so any non-null filter
  yields zero rows (see "Conflicts / pending").
- A null catalog/schema/table pointer with a negative `NameLength` succeeds
  (unconstrained or mode-selecting); a non-null pointer with the same negative
  length is `HY090`.

### 4. Ordered argument reads

The ANSI operation is evaluated left to right: handle, connection, clear
diagnostics, open-cursor gate, all six filter reads, the both-table-null check,
environment, `begin_catalog_call`, request. The wide form must keep that order.
Because all six reads precede the both-table-null check and all six length
failures post the same `HY090`, the relative order among the six reads is **not
observable**; what is observable is:

- `SQL_INVALID_HANDLE` (null, wrong-type, stale/freed, disconnected) precedes
  everything and carries no diagnostic.
- The open-cursor `24000` check precedes the filter reads and the both-null
  check, so an open cursor with both tables null is `24000`, not `HY009`, and an
  open cursor with a bad length is `24000`, not `HY090`.
- The six filter reads precede the both-table-null check, so a non-null name
  with a negative length and both tables null is `HY090`, not `HY009`.
- A null table pointer ignores its length, so both table pointers null with
  `NameLength3`/`NameLength6` `-5` is `HY009`, not `HY090`.
- The filter reads and the both-null check precede the `get_env` lookup
  (`08001`) and the request, so a bad length or two null tables sends no
  `get_foreign_keys` frame.
- A single null table (the other present) is legal and selects the first or
  second mode; it is not `HY009`.

### 5. `HY009`: the both-null table rule and the `SQL_TRUE` identifier clauses

`HY009` is **produced by this host** when `PKTableName` and `FKTableName` are
both null pointers, matching the reference's first `HY009` clause and the ANSI
capture (`sql_foreign_keys_both_null`,
`sql_foreign_keys_null_vs_empty`). `SQL_ATTR_METADATA_ID` is implemented at
statement and connection scope (phase 5; the sidecar resolves statement
setting, else connection setting, else `SQL_FALSE`). Under effective
`SQL_TRUE` all six names are identifiers and any null pointer — a catalog,
schema, or either table name, including a single null table — is `HY009`;
under `SQL_FALSE` a single null table is the mode selector. The `SQL_TRUE`
paths are reference-derived phase-5 scenarios (`foreign_keys_metadata_id_true_*`,
`wide_metadata_id_true_identifier_semantics`), and the wide form mirrors ANSI.

The phase-4 capture classified `HY009` as `flex/dm` because the SQL Server
Driver Manager screened the null pair before the driver; the direct-FFI wide
test calls the DLL and the host itself returns the same `SQL_ERROR`/`HY009`.
This is the same producer difference documented for `HY090` in the ANSI
capture, not a behavior conflict.

### 6. Cursor state: an open cursor is `24000`, before any state change

The ANSI host checks `handles::lock(&stmt.result).is_some()` after clearing
diagnostics and before reading the filters or the both-null rule. The
reference's `24000` row covers both "`SQLFetch` was called" and "`SQLFetch` had
not been called"; the host reports `24000` for any open cursor. The open cursor
is not replaced or closed. The wide form must apply the same check at the same
point.

### 7. `SQLDisconnect` leaves a disconnected statement, not `08003`

`SQLDisconnect` invalidates the connection's live statement handles (D1), so a
call on a previously live statement is `SQL_INVALID_HANDLE`, never `08003`.
`08003` is not produced by `SQLForeignKeys` in any reachable state (a statement
cannot be allocated without an open connection). The wide form inherits this.

### 8. Result-set handling and truncation are unchanged

`SQLForeignKeysW` writes no application buffer. A successful call installs the
sidecar reply's fourteen-column `Result` and first `Page` through the same
`install_catalog_result` path as ANSI, so `SQLNumResultCols`, `SQLFetch`,
`SQLGetData`, `SQLBindCol`, `SQLDescribeCol`, `SQLColAttribute`, and
`SQLRowCount` read it exactly as they do after ANSI `SQLForeignKeys`. The
character columns are `SQL_WVARCHAR` in the backend metadata (the ANSI capture's
shape) and the four numeric columns are `SQL_SMALLINT`; the host installs that
shape unchanged. Truncation is a `SQLGetData`/`SQLBindCol` concern, not a
`SQLForeignKeysW` concern; no `01004` is posted by this function. Later pages
are fetched through the existing `fetch` request keyed by
`(connection_id, statement_id)`.

### 9. Sidecar mapping is inherited unchanged

- A sidecar rejection is mapped from the operation reply's `sql_state` (empty ->
  `HY000`); the mock's `foreign-keys-fail` mode mirrors the other catalog
  failures.
- An unexpected response (not an `Operation`) is `HY000`.
- A transport failure is `08S01` and shuts the sidecar down.
- A successful reply installs the catalog result; a failure leaves the statement
  idle (`begin_catalog_call` already cleared the query, prepared state, result,
  and IRD before the request).
- `get_env` failing (environment token missing) is `08001`; this is a defensive
  path and is not staged.

### 10. `SQLGetFunctions` id

`SQL_API_SQLFOREIGNKEYS` is **60** (`sdk/src/odbc/functions.rs`, line 126) and is
already `true`. The wide symbol shares id 60 with the ANSI symbol, exactly as
the other wide symbols share their ANSI ids. The supported bitmap and the
individual answers do not change; only the export count and the wide-id comment
in `test-harness/tests/connection_get_functions.rs` need updating.

## Host behavior contract

`SQLForeignKeysW` mirrors ANSI `SQLForeignKeys`; only the six name pointers and
their lengths change. Validation and call order, checked in this order:

1. **Handle.** `guard_with_handle(SQL_HANDLE_STMT, ...)`; null, wrong-type,
   bogus, or stale/freed token -> `SQL_INVALID_HANDLE`, no diagnostic.
2. **Connection.** Resolve the statement's DBC; a disconnected connection ->
   `SQL_INVALID_HANDLE` (the state `SQLDisconnect` leaves behind, D1). Not
   `08003`.
3. **Clear diagnostics** (`stmt.diags.clear()`).
4. **Open cursor.** A result currently installed on the statement ->
   `SQL_ERROR`/`24000`, before reading any filter or changing state.
5. **Read the six filters**, left to right (`PKCatalogName`,
   `PKSchemaName`, `PKTableName`, `FKCatalogName`, `FKSchemaName`,
   `FKTableName`), each with `read_wide_filter`: null -> `None` (its length is
   ignored); otherwise `SQL_NTS` scans, a negative other than `SQL_NTS` ->
   `SQL_ERROR`/`HY090` (nothing written, no request), a positive length selects
   that many `SQLWCHAR` units. The first failure wins; all six reads precede the
   next check.
6. **Both table names.** `pk_table.is_none() && fk_table.is_none()` ->
   `SQL_ERROR`/`HY009` (a single null table selects a mode). This check follows
   the six reads and precedes the environment lookup.
7. **Environment.** Missing environment -> `SQL_ERROR`/`08001` (defensive).
8. **Begin the catalog call**: clear the prepared query, prior result, row
   count, and IRD (`stmt.begin_catalog_call()`).
9. **Request.** Send `GetForeignKeysRequest { connection_id, statement_id,
   pk_catalog, pk_schema, pk_table, fk_catalog, fk_schema, fk_table,
   max_rows: PAGE_SIZE }` through the existing `get_foreign_keys` frame (id 28);
   on success install `Result`/first `Page` (`install_catalog_result`); map a
   failure as in resolved decision 9.

The wide form forwards the decoded UTF-16 filters to the same UTF-8 protobuf
fields the ANSI form fills (all six optional strings), so the backend's
literal-value semantics and the mock's `filtered_foreign_keys` are unchanged.
The null/empty distinction is the protobuf field presence.

### SQLSTATEs this slice can produce

- **Produced by `SQLForeignKeysW`:** `HY090` (a non-null name pointer with a
  negative length other than `SQL_NTS`), `HY009` (both table names null),
  `24000` (open cursor), and the inherited sidecar states `HY000`, `08S01` (plus
  a backend-supplied state such as `HYT00` in the `foreign-keys-fail` mock
  mode).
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
captured through ANSI `SQLForeignKeys` (`sql_foreign_keys_*`), and no SQL Server
capture exists for the wide entrypoint. Each row is a host/ABI test scenario,
classified for replay. All rows are exercised in
`sdk/abi-tests/tests/catalog.rs::foreign_keys_w_through_the_dll`.

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `foreign_keys_w_both_tables` | `PKTableName` `customers` and `FKTableName` `orders` return the fourteen reference columns and the one sample pair row (NULL catalogs/schemas, `customers.customer_id` -> `orders.customer_id`, `KEY_SEQ` 1, rules 1/1, `FK_orders_customers`/`PK_customers`, `DEFERRABILITY` 7), row count `-1`, and clear diagnostics. | none / portable | ABI 1 |
| `foreign_keys_w_matches_ansi` | The wide call installs the same fourteen columns and the same row as ANSI `SQLForeignKeys` for the same filters. | none / portable | ABI 2 |
| `foreign_keys_w_pk_mode` | `PKTableName` `customers` with the FK side null returns the primary key and the foreign keys that refer to it (one row). | none / portable | ABI 3 |
| `foreign_keys_w_fk_mode` | `FKTableName` `orders` with the PK side null returns the foreign keys in it and their primary keys (one row). | none / portable | ABI 4 |
| `foreign_keys_w_length_counts_wchar_units` | `PKTableName` `customers` with `NameLength3` 9 and `FKTableName` `orders` with `NameLength6` 6 select the one row, pinning `SQLWCHAR`-unit counting. | none / portable | ABI 5 |
| `foreign_keys_w_literal_not_pattern` | `PKTableName` `c%` and `FKTableName` `orders%` match nothing, proving literal values rather than search patterns. | none / portable | ABI 6 |
| `foreign_keys_w_no_match` | An unknown table name is a successful fourteen-column, zero-row result with row count 0. | none / portable | ABI 7 |
| `foreign_keys_w_catalog_schema_forwarded` | Non-null catalog/schema filters (including `""`) are forwarded and match nothing in the sample; null is unconstrained. | none / portable | ABI 8 |
| `foreign_keys_w_empty_string_vs_null` | `""` is a literal empty table name (zero rows); a null table leaves that side unconstrained; a null catalog/schema is unconstrained. | none / portable | ABI 9 |
| `foreign_keys_w_both_tables_null` | Two null table pointers are `HY009`; a null pointer ignores its length, but the six filter reads precede the both-null check, so a bad length on a non-null name is `HY090`. | none / portable | ABI 10 |
| `foreign_keys_w_negative_name_length` | Each of the six non-null name pointers with `-5` is `HY090`, installs nothing, and sends no request. | none / portable | ABI 11 |
| `foreign_keys_w_null_pointer_ignores_length` | A null catalog/schema/table pointer with a negative length succeeds or is mode-selecting, while a non-null one is `HY090`. | none / portable | ABI 12 |
| `foreign_keys_w_cursor_state_precedes_filters` | An open cursor is `24000` even with both tables null or a negative length, and the cursor is untouched. | none / portable | ABI 13 |
| `foreign_keys_w_clears_prepared_state` | A successful wide catalog call clears the prepared query, so the next `SQLExecute` is `HY010`. | none / portable | ABI 14 |
| `foreign_keys_w_forwards_get_foreign_keys` | A successful call sends one `request get_foreign_keys` frame; a `HY090` or `HY009` call sends none. | none / portable | ABI 15 |
| `foreign_keys_w_sidecar_rejection` | A `foreign-keys-fail` rejection is mapped to its SQLSTATE (`HYT00`). | none / portable | ABI 16 |
| `foreign_keys_w_transport_failure` | A dead sidecar is `08S01`. | none / portable | ABI 17 |
| `foreign_keys_w_get_functions_id` | `SQLGetFunctions` reports id 60 supported for the ANSI/wide pair. | none / portable | ABI 18 |
| `foreign_keys_w_invalid_handles` | Null, wrong-type, freed, and post-disconnect statements are `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates invalid handles before the driver) | ABI 19 |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change.

## Expected outcomes

The setup connects with `DSN=mock`; the mock's sample catalog has one foreign
key: `orders.customer_id` refers to `customers.customer_id`, with NULL catalog
and schema on both sides, `KEY_SEQ` 1, `UPDATE_RULE`/`DELETE_RULE` 1,
`FK_NAME` `FK_orders_customers`, `PK_NAME` `PK_customers`, and
`DEFERRABILITY` 7. The fourteen columns are `PKTABLE_CAT`, `PKTABLE_SCHEM`,
`PKTABLE_NAME`, `PKCOLUMN_NAME`, `FKTABLE_CAT`, `FKTABLE_SCHEM`,
`FKTABLE_NAME`, `FKCOLUMN_NAME`, `KEY_SEQ`, `UPDATE_RULE`, `DELETE_RULE`,
`FK_NAME`, `PK_NAME`, `DEFERRABILITY` (character columns `SQL_WVARCHAR`, the
four numeric columns `SQL_SMALLINT`). Rows are read with ANSI `SQLGetData`
(`SQL_C_CHAR` for text, `SQL_C_SLONG` for the numeric columns); NULL cells
report `SQL_NULL_DATA`.

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLForeignKeysW` | `PKTableName` `customers`, `FKTableName` `orders`; all else null, `SQL_NTS` | `SQL_SUCCESS` | — | 14 columns; 1 row: cat/schem NULL on both sides, `customers`, `customer_id`, `orders`, `customer_id`, `KEY_SEQ` 1, `UPDATE_RULE` 1, `DELETE_RULE` 1, `FK_orders_customers`, `PK_customers`, `DEFERRABILITY` 7; row count `-1`; no diagnostic |
| `SQLForeignKeys` (ANSI) | the same filters | `SQL_SUCCESS` | — | identical 14 columns and row |
| `SQLForeignKeysW` | `PKTableName` `customers`, FK side null, `SQL_NTS` | `SQL_SUCCESS` | — | 1 row (the sample pair) |
| `SQLForeignKeysW` | `FKTableName` `orders`, PK side null, `SQL_NTS` | `SQL_SUCCESS` | — | 1 row (the sample pair) |
| `SQLForeignKeysW` | `PKTableName` `customers` `NameLength3` 9, FK side null | `SQL_SUCCESS` | — | 1 row `customers`/`customer_id` (WCHAR units; a byte reading would read `cust`, zero rows) |
| `SQLForeignKeysW` | `FKTableName` `orders` `NameLength6` 6, PK side null | `SQL_SUCCESS` | — | 1 row `orders`/`customer_id` |
| `SQLForeignKeysW` | `PKTableName` `c%`, `SQL_NTS`, FK side null | `SQL_SUCCESS` | — | 14 columns; no rows; row count 0 (literal; a pattern reading would match `customers`) |
| `SQLForeignKeysW` | `FKTableName` `orders%`, `SQL_NTS`, PK side null | `SQL_SUCCESS` | — | no rows (literal `%`; a pattern reading would match `orders`) |
| `SQLForeignKeysW` | `PKTableName` `no_such_table_xyz`, `SQL_NTS` | `SQL_SUCCESS` | — | 14 columns; no rows; row count 0 |
| `SQLForeignKeysW` | `FKTableName` `""`, length 0, PK side null | `SQL_SUCCESS` | — | no rows (literal empty name) |
| `SQLForeignKeysW` | `PKTableName` `""`, `SQL_NTS`, FK side null | `SQL_SUCCESS` | — | no rows |
| `SQLForeignKeysW` | catalog/schema null with `customers`/`orders` | `SQL_SUCCESS` | — | 1 row (null is unconstrained) |
| `SQLForeignKeysW` | `PKCatalogName` `flex_odbc_test`, `PKTableName` `customers`, FK side null | `SQL_SUCCESS` | — | no rows (the sample has no catalog) |
| `SQLForeignKeysW` | `PKSchemaName` `dbo`, `PKTableName` `customers`, FK side null | `SQL_SUCCESS` | — | no rows (the sample has no schema) |
| `SQLForeignKeysW` | `FKCatalogName` `""`, length 0, `FKTableName` `orders` | `SQL_SUCCESS` | — | no rows (any non-null catalog filter misses the NULL sample catalog) |
| `SQLForeignKeysW` | `FKSchemaName` `""`, length 0, `FKTableName` `orders` | `SQL_SUCCESS` | — | no rows |
| `SQLForeignKeysW` | all six pointers null | `SQL_ERROR` | `HY009` | nothing installed; no `get_foreign_keys` frame |
| `SQLForeignKeysW` | both table pointers null, `NameLength3`/`NameLength6` `-5` | `SQL_ERROR` | `HY009` | a null pointer ignores its length |
| `SQLForeignKeysW` | both table pointers null, `PKCatalogName` `"x"` with `-5` | `SQL_ERROR` | `HY090` | the six reads precede the both-null check |
| `SQLForeignKeysW` | each non-null name pointer with `-5`, valid tables where needed | `SQL_ERROR` | `HY090` | nothing installed; no `get_foreign_keys` frame |
| `SQLForeignKeysW` | a null catalog/schema/table pointer with `-5`, the other table valid | `SQL_SUCCESS` | — | the valid mode row (a null pointer ignores its length) |
| `SQLForeignKeysW` | open cursor, both tables null | `SQL_ERROR` | `24000` | open cursor untouched (gate precedes `HY009`) |
| `SQLForeignKeysW` | open cursor, `NameLength6` `-5` | `SQL_ERROR` | `24000` | open cursor untouched (gate precedes `HY090`) |
| `SQLForeignKeysW` | after `SQLPrepare`, `customers`/`orders` | `SQL_SUCCESS` | — | catalog installed; prepared state cleared |
| `SQLExecute` | after the catalog call and `SQLCloseCursor` | `SQL_ERROR` | `HY010` | nothing executed |
| `SQLForeignKeysW` | `foreign-keys-fail`, state `HYT00` | `SQL_ERROR` | `HYT00` | mapped from the operation reply |
| `SQLForeignKeysW` | `die-after-connect` | `SQL_ERROR` | `08S01` | sidecar shut down |
| `SQLGetFunctions` | id 60 | `SQL_SUCCESS` | — | `SQL_TRUE` |
| `SQLForeignKeysW` | null / DBC-as-STMT / freed STMT / post-disconnect | `SQL_INVALID_HANDLE` | — | no diagnostic |

## Test plan

### `sdk/abi-tests/tests/catalog.rs::foreign_keys_w_through_the_dll`

Mirror `primary_keys_w_through_the_dll` (line 11809) and
`columns_w_through_the_dll`: the same `CONFIG_ENV_LOCK`, temporary
`driver.properties`, `mock_sidecar_path()`, `library()`, and cleanup. Add:

- `type ForeignKeysWFn = unsafe extern "system" fn(SqlHandle, *mut u16, i16,
  *mut u16, i16, *mut u16, i16, *mut u16, i16, *mut u16, i16, *mut u16, i16)
  -> SqlReturn;` and resolve `b"SQLForeignKeysW\0"`.
- Reuse `wide(text) -> Vec<u16>` (line 974) and `diagnostic_state` (line
  986) with the existing ANSI `GetDiagRecFn`.
- Resolve the existing `AllocHandleFn`, `FreeHandleFn`, `SetEnvAttrFn`,
  `DriverConnectFn`, `DisconnectFn`, `ForeignKeysFn` (ANSI; add it beside
  `PrimaryKeysFn` if absent), `NumResultColsFn`, `DescribeColFn`, `FetchFn`,
  `GetDataFn`, `CloseCursorFn`, `RowCountFn`, `ExecDirectFn`, `PrepareFn`,
  `ExecuteFn`, and `GetFunctionsFn`.
- Set `MOCK_SIDECAR_REPORT` to a file in the temp dir for the frame-count step;
  the mock logs only `request get_foreign_keys` (it never echoes the filter
  values).

Setup: allocate the ENV, set `SQL_ATTR_ODBC_VERSION` to 3, allocate the DBC,
`SQLDriverConnect` with `DSN=mock;` (`SQL_NTS` -3, 128-byte output), allocate
one STMT, and use `wide(...)` buffers for the filters. A helper reads the one
row as `[Option<String>; 14]` with ANSI `SQLGetData`: columns 1, 2, 5, and 6
must be `SQL_NULL_DATA`; columns 3, 4, 7, 8, 12, and 13 are
`customers`, `customer_id`, `orders`, `customer_id`,
`FK_orders_customers`, and `PK_customers`; columns 9-11 and 14 are
`SQL_C_SLONG` reads of 1, 1, 1, and 7 (indicator 4).

1. **Both tables (all fourteen columns).** `SQLForeignKeysW(stmt, null, 0,
   null, 0, wide("customers"), -3, null, 0, null, 0, wide("orders"), -3)` ->
   `SQL_SUCCESS`; `SQLNumResultCols` 14; `SQLDescribeCol` 1-14 reports
   `PKTABLE_CAT`, `PKTABLE_SCHEM`, `PKTABLE_NAME`, `PKCOLUMN_NAME`,
   `FKTABLE_CAT`, `FKTABLE_SCHEM`, `FKTABLE_NAME`, `FKCOLUMN_NAME`, `KEY_SEQ`,
   `UPDATE_RULE`, `DELETE_RULE`, `FK_NAME`, `PK_NAME`, `DEFERRABILITY`;
   `SQLFetch` `SQL_SUCCESS` and the row helper reads the sample pair; the next
   `SQLFetch` is `SQL_NO_DATA`; `SQLRowCount` `-1`; ANSI `SQLGetDiagRec(stmt, 1,
   ...)` is `SQL_NO_DATA` (diagnostics cleared); `SQLCloseCursor`
   `SQL_SUCCESS`.
2. **ANSI parity.** ANSI `SQLForeignKeys(stmt, null, 0, null, 0,
   customers.as_mut_ptr(), -3, null, 0, null, 0, orders.as_mut_ptr(), -3)` ->
   `SQL_SUCCESS`; read the same fourteen-column count and the same row; close.
   Assert equality with step 1.
3. **PK mode.** `PKTableName` `wide("customers")`, FK side null -> 
   `SQL_SUCCESS`; one row (the sample pair); `SQLFetch` then `SQL_NO_DATA`;
   row count `-1`; close.
4. **FK mode.** `FKTableName` `wide("orders")`, PK side null -> `SQL_SUCCESS`;
   one row; close.
5. **WCHAR-unit length.** `PKTableName` `wide("customers")`, `NameLength3`
   **9**, FK side null -> `SQL_SUCCESS`; exactly one row `customers`. Then
   `FKTableName` `wide("orders")`, `NameLength6` **6**, PK side null ->
   `SQL_SUCCESS`; one row `orders`. A byte reading would have consumed four
   units (`cust`) or three (`ord`) and returned zero rows. Close between calls.
6. **Literal, not a pattern.** `PKTableName` `wide("c%")`, `SQL_NTS` ->
   `SQL_SUCCESS`; zero rows; row count 0. Then `FKTableName` `wide("orders%")`,
   `SQL_NTS` -> `SQL_SUCCESS`, zero rows. A search-pattern reading would have
   matched `customers` and `orders`. Close between calls.
7. **No match.** `PKTableName` `wide("no_such_table_xyz")`, `SQL_NTS` ->
   `SQL_SUCCESS`; `SQLNumResultCols` 14; `SQLFetch` `SQL_NO_DATA`;
   `SQLRowCount` 0. Close.
8. **Catalog/schema forwarded.** With `PKTableName` `customers` (FK side null):
   `PKCatalogName` `wide("flex_odbc_test")` `SQL_NTS` -> `SQL_SUCCESS`, zero
   rows; `PKSchemaName` `wide("dbo")` `SQL_NTS` -> zero rows; `PKCatalogName`
   `wide("")` `NameLength1` 0 -> zero rows. With `FKTableName` `orders` (PK
   side null): `FKCatalogName` `wide("")` `NameLength4` 0 -> zero rows;
   `FKSchemaName` `wide("")` `NameLength5` 0 -> zero rows. Close between calls.
   Null catalog/schema returns the one row (step 1).
9. **Empty string vs null.** `FKTableName` `wide("")` with `NameLength6` 0 and
   the PK side null -> `SQL_SUCCESS`, zero rows; `PKTableName` `wide("")` with
   `SQL_NTS` and the FK side null -> zero rows; each call closes its cursor.
   Then all six pointers null -> `SQL_ERROR`, `diagnostic_state` `HY009`.
   Then null catalog/schema with `customers`/`orders` -> one row again (null is
   unconstrained); close.
10. **Both tables null.** All six pointers null with `NameLength3`/`NameLength6`
    `-5` -> `SQL_ERROR`/`HY009` (a null pointer ignores its length). Then both
    table pointers null with a non-null `PKCatalogName` `wide("x")` and
    `NameLength1` `-5` -> `SQL_ERROR`/`HY090` (the six reads precede the
    both-null check). The statement stays idle (`SQLNumResultCols` ->
    `SQL_ERROR`/`HY010`), proving nothing was installed, and the
    `request get_foreign_keys` line count does not change.
11. **Negative lengths.** For each of the six positions in turn, pass `-5` with
    a non-null `wide("x")` pointer and valid tables where needed (e.g. PK
    table valid, FK table valid) -> `SQL_ERROR`, `diagnostic_state` `HY090`.
    The statement stays idle, and no `get_foreign_keys` frame is added.
12. **Null pointer ignores the length.** Catalog and schema null with all four
    `NameLength` set to `-5`, `PKTableName` `wide("customers")` `SQL_NTS`, FK
    side null -> `SQL_SUCCESS` and one row; close. A null table with `-5`
    is `HY009` (step 10), proving the null check, not `HY090`.
13. **Cursor state precedes the filters.** ANSI `SQLExecDirect` a two-column
    select (`select customer_id, name from customers`, `SQL_NTS`) ->
    `SQL_SUCCESS` (cursor open, nothing fetched); `SQLForeignKeysW` with both
    table pointers null -> `SQL_ERROR`, `diagnostic_state` `24000`; repeat with
    `FKTableName` `wide("orders")` and `NameLength6` `-5` ->
    `SQL_ERROR`/`24000`; `SQLNumResultCols` still 2 (the cursor is untouched).
    `SQLCloseCursor` -> `SQL_SUCCESS`.
14. **Prepared state cleared.** ANSI `SQLPrepare` the same select (`SQL_NTS`) ->
    `SQL_SUCCESS`; `SQLForeignKeysW` with `customers`/`orders` ->
    `SQL_SUCCESS`; `SQLCloseCursor` -> `SQL_SUCCESS`; `SQLExecute` ->
    `SQL_ERROR`, `diagnostic_state` `HY010`.
15. **Frames.** With `MOCK_SIDECAR_REPORT` set, count lines equal to
    `"request get_foreign_keys"` before and after a successful wide call
    (+1), after a `-5` filter length call (+0), and after an all-null call
    (+0). The mock does not echo the filter arguments; steps 3-9 are what prove
    the decoded filters reached the backend.
16. **Sidecar rejection.** Set `MOCK_SIDECAR_MODE=foreign-keys-fail` and
    `MOCK_SIDECAR_SQLSTATE=HYT00` **before** allocating a second ENV (the mock
    reads its mode at process start), connect a second DBC, allocate a second
    STMT, and call `SQLForeignKeysW` with `customers`/`orders` -> `SQL_ERROR`,
    `diagnostic_state` `HYT00`. Free the second STMT/DBC/ENV and remove the two
    variables.
17. **Transport failure.** Set `MOCK_SIDECAR_MODE=die-after-connect`, allocate
    a third ENV, connect, allocate a STMT, and call -> `SQL_ERROR`,
    `diagnostic_state` `08S01`. Free the handles and remove the variable.
18. **Function id.** ANSI `SQLGetFunctions(dbc, 60, &mut supported)` ->
    `SQL_SUCCESS`, `supported == SQL_TRUE`; the id is shared by both symbols
    and the bitmap is unchanged.
19. **Invalid handles.** `SQLForeignKeysW(null, ...)` ->
    `SQL_INVALID_HANDLE`; `SQLForeignKeysW(dbc, ...)` (a DBC token passed as a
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

- `sdk/abi-tests/tests/catalog.rs`: `primary_keys_w_through_the_dll` is the
  wide ABI shape; the ANSI `SQLForeignKeys` export is already in
  `sdk/abi-tests/exported-symbols.txt`, so add `ForeignKeysFn` and the wide test
  beside it.
- `test-harness/tests/statement_foreign_keys.rs`: the SDK conformance test of
  record for the ANSI channel (the fourteen reference columns and types, the
  three modes, the literal `c%` probe, the both-null `HY009`, the negative
  length `HY090`, the open-cursor `24000`, the prepared-state `HY010`, the
  `foreign-keys-fail` mapping, and the null handle).
- Captured replay scenarios (unchanged): `sql_foreign_keys_pk_table`,
  `sql_foreign_keys_fk_table`, `sql_foreign_keys_both_tables`,
  `sql_foreign_keys_pk_table_wildcard`, `sql_foreign_keys_schema`,
  `sql_foreign_keys_schema_no_match`, `sql_foreign_keys_catalog`,
  `sql_foreign_keys_catalog_no_match`, `sql_foreign_keys_no_match`,
  `sql_foreign_keys_open_cursor`, `sql_foreign_keys_after_prepare`,
  `sql_foreign_keys_then_metadata`, `sql_foreign_keys_then_fetch`, plus the
  `dm` scenarios `sql_foreign_keys_both_null`, `sql_foreign_keys_null_vs_empty`,
  `sql_foreign_keys_negative_length`, and `sql_foreign_keys_null_handle`.

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, `SUPPORTED_CALLS`,
  and `KNOWN_CALLS` are unchanged; the replay runner keeps driving ANSI
  `SQLForeignKeys` only (its `"SQLForeignKeys"` mapping at
  `function_baseline_replay.rs`, line 765, stays as it is).
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). The
  `replayable_scenarios_are_the_expected_set` list is unchanged; it already
  contains the thirteen `sql_foreign_keys_*` flex/portable scenarios (lines
  1980-1992).
- Every existing `sql_foreign_keys_*` scenario keeps its outcome: the thirteen
  flex/portable ones (`pk_table`, `fk_table`, `both_tables`,
  `pk_table_wildcard`, `schema`, `schema_no_match`, `catalog`,
  `catalog_no_match`, `no_match`, `open_cursor`, `after_prepare`,
  `then_metadata`, `then_fetch`) replay green; the four `dm` ones
  (`both_null`, `null_vs_empty`, `negative_length`, `null_handle`) are never
  replayed. `SQLForeignKeysW` does not touch the capture or the ANSI result.
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `set_env_attr_invalid_attribute`, `connect_empty_connection_string`, and
  `diag_rec_iteration` are unchanged.
- The Power BI Import fixture's `SQLForeignKeysW` probe is recorded in that
  fixture's `knownMissingFunctions`, not as a data-session replay step
  (`docs/archive/deferred.md`, 2026-12-02), so it does not enter the flex/portable set
  with this change.
- Assertions: direct `assert_eq!` in the ABI test for the return code, the
  `SQLNumResultCols`/`SQLDescribeCol`/`SQLFetch`/`SQLGetData`/`SQLRowCount`
  result shape, the `SQLGetFunctions` answer, and untouched state;
  `diagnostic_state` for `HY009`, `HY090`, `24000`, `HYT00`, and `08S01`. No
  `step_matches` changes.

Per-scenario replay outcome (no capture scenario is added):

| Scenario | Oracle | Replay / portability |
|---|---|---|
| `foreign_keys_w_both_tables` | ABI 1 | no replay (reference-derived ABI) |
| `foreign_keys_w_matches_ansi` | ABI 2 | no replay |
| `foreign_keys_w_pk_mode` | ABI 3 | no replay |
| `foreign_keys_w_fk_mode` | ABI 4 | no replay |
| `foreign_keys_w_length_counts_wchar_units` | ABI 5 | no replay |
| `foreign_keys_w_literal_not_pattern` | ABI 6 | no replay |
| `foreign_keys_w_no_match` | ABI 7 | no replay |
| `foreign_keys_w_catalog_schema_forwarded` | ABI 8 | no replay |
| `foreign_keys_w_empty_string_vs_null` | ABI 9 | no replay |
| `foreign_keys_w_both_tables_null` | ABI 10 | no replay |
| `foreign_keys_w_negative_name_length` | ABI 11 | no replay |
| `foreign_keys_w_null_pointer_ignores_length` | ABI 12 | no replay |
| `foreign_keys_w_cursor_state_precedes_filters` | ABI 13 | no replay |
| `foreign_keys_w_clears_prepared_state` | ABI 14 | no replay |
| `foreign_keys_w_forwards_get_foreign_keys` | ABI 15 | no replay |
| `foreign_keys_w_sidecar_rejection` | ABI 16 | no replay |
| `foreign_keys_w_transport_failure` | ABI 17 | no replay |
| `foreign_keys_w_get_functions_id` | ABI 18 | no replay |
| `foreign_keys_w_invalid_handles` | ABI 19 | no replay (dm reference-only) |

## Shared-file updates (coder)

Numbers recomputed from the tree on this branch; do not copy them from the
brief.

- `sdk/abi-tests/exported-symbols.txt`: add `"SQLForeignKeysW"` after
  `"SQLForeignKeys"`. `sdk/abi-tests/tests/export_table.rs` compares the actual
  DLL export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` then covers the
  symbol. Add `ForeignKeysFn` (beside
  `PrimaryKeysFn`, line 255) and `ForeignKeysWFn` (beside `PrimaryKeysWFn`,
  line 257), and add `foreign_keys_w_through_the_dll`.
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/developer/conformance-matrix.md`: title "the 57 exports" -> "the 58 exports"
  (line 1); add a `SQLForeignKeysW` row after `SQLForeignKeys` (line 66) with
  UTF-16LE filters, `SQLWCHAR`-counted `NameLength1..6`, all six names as
  literal values (never patterns), both table names null as `HY009` and a
  single null table as the mode selector (null catalog/schema unconstrained;
  `""` denotes the empty catalog/schema/table), a negative length other than
  `SQL_NTS` on a non-null pointer as `HY090`, the open-cursor `24000` gate
  before the filter reads and the both-null check, the identical fourteen-column
  result set, and the inherited `HYT00`/`HY000`/`08S01` mapping;
  reference-derived, ABI `foreign_keys_w_through_the_dll`. Extend the
  no-capture note (lines 107-123) from seventeen to eighteen wide entrypoints
  and name `SQLForeignKeysW`; state that its lengths are `SQLWCHAR` units like
  `SQLTablesW`/`SQLColumnsW`/`SQLPrimaryKeysW`.
- `docs/handoff.md`: "57 exports" -> 58 (line 29); add `SQLForeignKeysW` to the
  surface list (line 33) and to both wide lists (lines 38 and 40-44); change
  "seventeen Phase 5 wide entrypoints" to eighteen (line 40); remove
  `SQLForeignKeysW` from the remaining W-list (lines 47 and 61). The replay
  counts (238 passed, 3 pending, 0 failed) are unchanged.
- `DEVELOPMENT.md`: "the 57 exports" -> 58 (line 202); the ABI test row `35`
  -> `36` (line 171).
- `docs/archive/roadmap.md`: Phase 5 ledger line (line 730) — add `SQLForeignKeysW` to
  the landed wide list and remove it from the remaining W-list; keep the
  remaining wide entrypoints listed.
- `sdk/src/odbc/ffi/mod.rs`: add `SQLForeignKeysW` to the `statement` re-export
  list (lines 35-41).
- `sdk/src/odbc/functions.rs`: **no change.** `SQL_API_SQLFOREIGNKEYS` (60)
  covers both symbols and is already `true` (line 126).
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 42)`. Update the comment (lines 140-143) to "58
  exported symbols over 40 supported ids (the eighteen W symbols share ids 6,
  7, 8, 11, 19, 40, 41, 45, 47, 54, 60, 65, 1007, 1010, 1011, 1014, 1016, and
  1020)". The `SQL_API_SQLFOREIGNKEYS` id is already in the supported set; only
  the comment changes.
- `sdk/src/odbc/ffi/statement.rs`: add `SQLForeignKeysW` beside the ANSI
  entrypoint under `guard_with_handle` + the same handle/connection/cursor/
  filter/both-null order. Prefer factoring the shared flow out of `foreign_keys`
  the way `tables(...)`/`columns(...)` serve both forms, with a `wide` flag
  selecting `read_wide_filter`; keep the six reads before the both-null check.
  Reuse `ForeignKeyFilters`, the existing `get_foreign_keys` request,
  `begin_catalog_call`, and `install_catalog_result`. No protocol change.
- The mock and the CSV samples: **no change.** They already answer
  `get_foreign_keys` and expose the sample pair; the width is a host-boundary
  concern only.
- `.claude/rules/odbc-behavior.md` and `.claude/rules/wire-protocol.md`:
  **architect-owned.** `docs/archive/deferred.md` (2026-12-05) records that the rule
  files are stale after `SQLForeignKeys`; the wide slice does not make writes
  under `.claude/` a coder task. When permitted, the `SQLTables` bullet's "Only
  `SQLForeignKeys` remains" and the wide count/list need the ANSI + wide forms,
  a `SQLForeignKeys`/`SQLForeignKeysW` bullet, and `get_foreign_keys = 28` in
  the wire-protocol envelope if PR #118 omitted it.

## Conflicts / pending

- **No SQL Server capture exists** for `SQLForeignKeysW`; the ANSI
  `sql_foreign_keys_*` captures and the direct-FFI ABI test are the only
  oracle. The capture-based replay set is unchanged.
- **The function page is silent on the null-pointer rule for
  catalog/schema.** The Arguments section states only the empty-string
  semantics and the metadata-id behavior; the landed ANSI host
  (`read_filter`) defines a null catalog/schema as the unconstrained filter.
  The wide form mirrors ANSI; this is a documented reference gap, not a
  capture conflict.
- **`HY009` is host-produced for two null table names.** The reference marks
  the row (DM) and the phase-4 capture shows the Driver Manager producing it
  (`flex/dm`); the direct-FFI wide test calls the DLL, so the host produces the
  same `SQL_ERROR`/`HY009` (the same producer difference already documented
  for `HY090`). The `SQL_ATTR_METADATA_ID == SQL_TRUE` null-identifier `HY009`
  paths are reference-derived phase-5 scenarios (the attribute is implemented;
  this wide fixture leaves it at the `SQL_FALSE` default).
- **Read order pins `HY090` ahead of `HY009`.** The landed ANSI host reads all
  six filters before the both-table-null check, so a non-null name with a
  negative length and two null tables is `HY090`. The reference does not
  order the two rules; this spec pins the ANSI template. A null table pointer
  still ignores its length, so both tables null with a bad length on the table
  itself is `HY009`.
- **Catalog/schema matching is backend-owned, and the mock models the sample's
  catalog/schema as NULL.** Any non-null `CatalogName`/`SchemaName` filter
  (literal or `""`) yields zero rows; the reference's "`""` denotes tables
  without a catalog/schema" is not positively staged, matching the
  `SQLTablesW`/`SQLColumnsW`/`SQLPrimaryKeysW` precedent.
- **The mock cannot echo catalog filter arguments.** `MOCK_SIDECAR_REPORT`
  logs only `request get_foreign_keys`, so no ABI step asserts the forwarded
  string bytes. The literal, empty/null, catalog/schema, mode, and unit-count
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
- **Per-mode ordering is reference-only.** The sample schema has one foreign
  key, so the capture and the mock cannot distinguish orders; no scenario
  matches row order or values. The backend contract still follows the
  reference rule for each mode.
