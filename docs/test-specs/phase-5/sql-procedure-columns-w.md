# SQLProcedureColumnsW (Phase 5)

## Reference

- [SQLProcedureColumns function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprocedurecolumns-function?view=sql-server-ver17)
  (fetched 2026-12-06; source of the digest: the Summary, the Syntax block,
  all four arguments and their `NameLength` rules, the literal-catalog versus
  search-pattern sentences, the Returns line, the complete Diagnostics/SQLSTATE
  table, and the Comments on the ordering, the renames, the added columns, and
  the nineteen-column result set)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  (fetched 2026-12-06; states count-of-characters versus count-of-bytes, defines
  count-of-characters as WCHAR (16-bit words) for Unicode functions, and lists
  `SQLProcedureColumns` among the functions with ANSI and W versions)
- Windows SDK `um/sql.h` (10.0.26100.0) for `SQLWCHAR` (16-bit on Windows),
  `SQLSMALLINT`, `SQLRETURN`, and `SQL_NTS`; `um/sqlext.h` for the catalog
  SQLSTATEs and the `COLUMN_TYPE` constants (`SQL_PARAM_TYPE_UNKNOWN`,
  `SQL_PARAM_INPUT`, `SQL_PARAM_INPUT_OUTPUT`, `SQL_PARAM_OUTPUT`,
  `SQL_RETURN_VALUE`, `SQL_RESULT_COL`).

This is a **reference-derived spec**. There is no SQL Server capture for the
wide entrypoint: the SQL Server ANSI driver exports no W entrypoint, CI has no
SQL Server, and `SQLProcedureColumns` is a sidecar-backed catalog function whose
captured rows are SQL-Server-specific. No `ScenarioDefinition` is added and
`test-data/expected/function-baselines.json`, `REQUIRED_SCENARIOS`, and
`test-data/expected/*` are unchanged. The precedents are
`docs/test-specs/phase-5/sql-procedure-columns.md` (the landed ANSI behavior this
form mirrors), `docs/test-specs/phase-5/sql-procedures-w.md` (the closest,
most recent reference-derived wide catalog spec and the spec shape), and
`docs/test-specs/phase-5/sql-statistics-w.md` (`read_wide_filter`,
`SQLWCHAR`-counted `NameLength`, null versus empty, the open-cursor gate). The
test of record is the direct-FFI ABI test
`procedure_columns_w_through_the_dll`; the capture-based replay set,
`PENDING_REPLAY` table, and golden list are unchanged.

The target is `SQLProcedureColumnsW` only (D18). The ANSI `SQLProcedureColumns`
is landed on `main` (PR #143, commit `2a55941`;
`sdk/src/odbc/ffi/statement.rs`, shared body `procedure_columns` at line 3249,
ANSI export at line 3365) and is the behavioral template: it validates the
handle and connection, runs the open-cursor gate, reads the four filters left
to right, forwards them in a `get_procedure_columns` request (envelope field
32), and installs the reply's nineteen-column `Result` and first `Page`. The
wide form changes only the boundary: the four name pointers are `SQLWCHAR *`
(UTF-16LE) and `NameLength1..4` count `SQLWCHAR` (16-bit) units. No protocol
frame or request field is added and the sidecar is unaware of the width.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Summary

**SQLProcedureColumns** returns the list of input and output parameters, as well
as the columns that make up the result set for the specified procedures. The
driver returns the information as a result set on the specified statement.

### Syntax

```cpp
SQLRETURN SQLProcedureColumns(
     SQLHSTMT      StatementHandle,
     SQLCHAR *     CatalogName,
     SQLSMALLINT   NameLength1,
     SQLCHAR *     SchemaName,
     SQLSMALLINT   NameLength2,
     SQLCHAR *     ProcName,
     SQLSMALLINT   NameLength3,
     SQLCHAR *     ColumnName,
     SQLSMALLINT   NameLength4);
```

The wide form `SQLProcedureColumnsW` substitutes `SQLWCHAR *` for each of the
four name pointers; the four `NameLength` arguments stay `SQLSMALLINT` and count
`SQLWCHAR` units (see "Unicode argument units").

### Arguments

*StatementHandle* [Input] Statement handle.

*CatalogName* [Input] Procedure catalog name. If a driver supports catalogs for
some procedures but not for others, such as when the driver retrieves data from
different DBMSs, an empty string ("") denotes those procedures that do not have
catalogs. *CatalogName* cannot contain a string search pattern.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*CatalogName* is treated as an identifier and its case is not significant. If
it is SQL\_FALSE, *CatalogName* is an ordinary argument; it is treated
literally, and its case is significant. For more information, see [Arguments in
Catalog Functions](../develop-app/arguments-in-catalog-functions).

*NameLength1* [Input] Length in characters of \**CatalogName*.

*SchemaName* [Input] String search pattern for procedure schema names. If a
driver supports schemas for some procedures but not for others, such as when
the driver retrieves data from different DBMSs, an empty string ("") denotes
those procedures that do not have schemas.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*SchemaName* is treated as an identifier and its case is not significant. If it
is SQL\_FALSE, *SchemaName* is a pattern value argument; it is treated
literally, and its case is significant.

*NameLength2* [Input] Length in characters of \**SchemaName*.

*ProcName* [Input] String search pattern for procedure names.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*ProcName* is treated as an identifier and its case is not significant. If it
is SQL\_FALSE, *ProcName* is a pattern value argument; it is treated literally,
and its case is significant.

*NameLength3* [Input] Length in characters of \**ProcName*.

*ColumnName* [Input] String search pattern for column names.

If the SQL\_ATTR\_METADATA\_ID statement attribute is set to SQL\_TRUE,
*ColumnName* is treated as an identifier and its case is not significant. If it
is SQL\_FALSE, *ColumnName* is a pattern value argument; it is treated
literally, and its case is significant.

*NameLength4* [Input] Length in characters of \**ColumnName*.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING, SQL\_ERROR, or
SQL\_INVALID\_HANDLE.

### SQLSTATE (Diagnostics)

When **SQLProcedureColumns** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLProcedureColumns** and explains each one in the context of this function;
the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the
Driver Manager. The return code associated with each SQLSTATE value is
SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL\_NO\_DATA, and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL\_NO\_DATA. A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLError** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | The SQL\_ATTR\_METADATA\_ID statement attribute was set to SQL\_TRUE, the *CatalogName* argument was a null pointer, and the SQL\_CATALOG\_NAME *InfoType* returns that catalog names are supported. (DM) The SQL\_ATTR\_METADATA\_ID statement attribute was set to SQL\_TRUE, and the *SchemaName*, *ProcName*, or *ColumnName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the SQLProcedureColumns function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the name length arguments was less than 0 but not equal to SQL\_NTS. The value of one of the name length arguments exceeded the maximum length value for the corresponding catalog, schema, procedure, or column name. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A procedure catalog was specified, and the driver or data source does not support catalogs. A procedure schema was specified, and the driver or data source does not support schemas. A string search pattern was specified for the procedure schema, procedure name, or column name, and the data source does not support search patterns for one or more of those arguments. The combination of the current settings of the SQL\_ATTR\_CONCURRENCY and SQL\_ATTR\_CURSOR\_TYPE statement attributes was not supported by the driver or data source. The SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_VARIABLE, and the SQL\_ATTR\_CURSOR\_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Comments (ordering, renames, result set)

This function is typically used before statement execution to retrieve
information about procedure parameters and the columns that make up the result
set or sets returned by the procedure, if any. For more information, see
[Procedures](../develop-app/procedures-odbc).

Note

**SQLProcedureColumns** might not return all columns used by a procedure. For
example, a driver might return only information about the parameters used by a
procedure and not the columns in a result set it generates.

The *SchemaName*, *ProcName*, and *ColumnName* arguments accept search patterns.
For more information about valid search patterns, see [Pattern Value
Arguments](../develop-app/pattern-value-arguments).

Note

For more information about the general use, arguments, and returned data of
ODBC catalog functions, see [Catalog Functions](../develop-app/catalog-functions).

**SQLProcedureColumns** returns the results as a standard result set, ordered by
PROCEDURE\_CAT, PROCEDURE\_SCHEM, PROCEDURE\_NAME, and COLUMN\_TYPE. Column names
are returned for each procedure in the following order: the name of the return
value, the names of each parameter in the procedure invocation (in call order),
and then the names of each column in the result set returned by the procedure
(in column order).

Applications should bind driver-specific columns relative to the end of the
result set. For more information, see [Data Returned by Catalog
Functions](../develop-app/data-returned-by-catalog-functions).

To determine the actual lengths of the PROCEDURE\_CAT, PROCEDURE\_SCHEM,
PROCEDURE\_NAME, and COLUMN\_NAME columns, an application can call
**SQLGetInfo** with the SQL\_MAX\_CATALOG\_NAME\_LEN,
SQL\_MAX\_SCHEMA\_NAME\_LEN, SQL\_MAX\_PROCEDURE\_NAME\_LEN, and
SQL\_MAX\_COLUMN\_NAME\_LEN options.

The following columns have been renamed for ODBC 3.*x*. The column name changes
do not affect backward compatibility because applications bind by column
number.

| ODBC 2.0 column | ODBC 3.*x*column |
| --- | --- |
| PROCEDURE\_QUALIFIER | PROCEDURE\_CAT |
| PROCEDURE \_OWNER | PROCEDURE\_SCHEM |
| PRECISION | COLUMN\_SIZE |
| LENGTH | BUFFER\_LENGTH |
| SCALE | DECIMAL\_DIGITS |
| RADIX | NUM\_PREC\_RADIX |

The following columns have been added to the results set returned by
**SQLProcedureColumns** for ODBC 3.*x*:

- COLUMN\_DEF
- DATETIME\_CODE
- CHAR\_OCTET\_LENGTH
- ORDINAL\_POSITION
- IS\_NULLABLE

The following table lists the columns in the result set. Additional columns
beyond column 19 (IS\_NULLABLE) can be defined by the driver. An application
should gain access to driver-specific columns by counting down from the end of
the result set rather than specifying an explicit ordinal position. For more
information, see [Data Returned by Catalog
Functions](../develop-app/data-returned-by-catalog-functions).

| Column name | Column number | Data type | Comments |
| --- | --- | --- | --- |
| PROCEDURE\_CAT (ODBC 2.0) | 1 | Varchar | Procedure catalog name; NULL if not applicable to the data source. If a driver supports catalogs for some procedures but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those procedures that do not have catalogs. |
| PROCEDURE\_SCHEM (ODBC 2.0) | 2 | Varchar | Procedure schema name; NULL if not applicable to the data source. If a driver supports schemas for some procedures but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those procedures that do not have schemas. |
| PROCEDURE\_NAME (ODBC 2.0) | 3 | Varchar not NULL | Procedure name. An empty string is returned for a procedure that does not have a name. |
| COLUMN\_NAME (ODBC 2.0) | 4 | Varchar not NULL | Procedure column name. The driver returns an empty string for a procedure column that does not have a name. |
| COLUMN\_TYPE (ODBC 2.0) | 5 | Smallint not NULL | Defines the procedure column as a parameter or a result set column: SQL\_PARAM\_TYPE\_UNKNOWN: The procedure column is a parameter whose type is unknown. (ODBC 1.0) SQL\_PARAM\_INPUT: The procedure column is an input parameter. (ODBC 1.0) SQL\_PARAM\_INPUT\_OUTPUT: The procedure column is an input/output parameter. (ODBC 1.0) SQL\_PARAM\_OUTPUT: The procedure column is an output parameter. (ODBC 2.0) SQL\_RETURN\_VALUE: The procedure column is the return value of the procedure. (ODBC 2.0) SQL\_RESULT\_COL: The procedure column is a result set column. (ODBC 1.0) |
| DATA\_TYPE (ODBC 2.0) | 6 | Smallint not NULL | SQL data type. This can be an ODBC SQL data type or a driver-specific SQL data type. For datetime and interval data types, this column returns the concise data types (for example, SQL\_TYPE\_TIME or SQL\_INTERVAL\_YEAR\_TO\_MONTH). For a list of valid ODBC SQL data types, see [SQL Data Types](../appendixes/sql-data-types) in Appendix D: Data Types. For information about driver-specific SQL data types, see the driver's documentation. |
| TYPE\_NAME (ODBC 2.0) | 7 | Varchar not NULL | Data source-dependent data type name; for example, "CHAR", "VARCHAR", "MONEY", "LONG VARBINARY", or "CHAR ( ) FOR BIT DATA". |
| COLUMN\_SIZE (ODBC 2.0) | 8 | Integer | The column size of the procedure column on the data source. NULL is returned for data types where column size is not applicable. For more information concerning precision, see [Column Size, Decimal Digits, Transfer Octet Length, and Display Size](../appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size) in Appendix D: Data Types. |
| BUFFER\_LENGTH (ODBC 2.0) | 9 | Integer | The length in bytes of data transferred on an **SQLGetData** or **SQLFetch** operation if SQL\_C\_DEFAULT is specified. For numeric data, this size may be different than the size of the data stored on the data source. For more information, see [Column Size, Decimal Digits, Transfer Octet Length, and Display Size](../appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size), in Appendix D: Data Types. |
| DECIMAL\_DIGITS (ODBC 2.0) | 10 | Smallint | The decimal digits of the procedure column on the data source. NULL is returned for data types where decimal digits is not applicable. For more information concerning decimal digits, see [Column Size, Decimal Digits, Transfer Octet Length, and Display Size](../appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size) in Appendix D: Data Types. |
| NUM\_PREC\_RADIX (ODBC 2.0) | 11 | Smallint | For numeric data types, either 10 or 2. If 10, the values in COLUMN\_SIZE and DECIMAL\_DIGITS give the number of decimal digits allowed for the column. For example, a DECIMAL(12,5) column would return a NUM\_PREC\_RADIX of 10, a COLUMN\_SIZE of 12, and a DECIMAL\_DIGITS of 5; a FLOAT column could return a NUM\_PREC\_RADIX of 10, a COLUMN\_SIZE of 15, and a DECIMAL\_DIGITS of NULL. If 2, the values in COLUMN\_SIZE and DECIMAL\_DIGITS give the number of bits allowed in the column. For example, a FLOAT column could return a NUM\_PREC\_RADIX of 2, a COLUMN\_SIZE of 53, and a DECIMAL\_DIGITS of NULL. NULL is returned for data types where NUM\_PREC\_RADIX is not applicable. |
| NULLABLE (ODBC 2.0) | 12 | Smallint not NULL | Whether the procedure column accepts a NULL value: SQL\_NO\_NULLS: The procedure column does not accept NULL values. SQL\_NULLABLE: The procedure column accepts NULL values. SQL\_NULLABLE\_UNKNOWN: It is not known if the procedure column accepts NULL values. |
| REMARKS (ODBC 2.0) | 13 | Varchar | A description of the procedure column. |
| COLUMN\_DEF (ODBC 3.0) | 14 | Varchar | The default value of the column. If NULL was specified as the default value, this column is the word NULL, not enclosed in quotation marks. If the default value cannot be represented without truncation, this column contains TRUNCATED, with no enclosing single quotation marks. If no default value was specified, this column is NULL. The value of COLUMN\_DEF can be used in generating a new column definition, except when it contains the value TRUNCATED. |
| SQL\_DATA\_TYPE (ODBC 3.0) | 15 | Smallint not NULL | The value of the SQL data type as it appears in the SQL\_DESC\_TYPE field of the descriptor. This column is the same as the DATA\_TYPE column, except for datetime and interval data types. For datetime and interval data types, the SQL\_DATA\_TYPE field in the result set will return SQL\_INTERVAL or SQL\_DATETIME, and the SQL\_DATETIME\_SUB field will return the subcode for the specific interval or datetime data type. (See [Appendix D: Data Types](../appendixes/appendix-d-data-types).) |
| SQL\_DATETIME\_SUB (ODBC 3.0) | 16 | Smallint | The subtype code for datetime and interval data types. For other data types, this column returns a NULL. |
| CHAR\_OCTET\_LENGTH (ODBC 3.0) | 17 | Integer | The maximum length in bytes of a character or binary data type column. For all other data types, this column returns a NULL. |
| ORDINAL\_POSITION (ODBC 3.0) | 18 | Integer not NULL | For input and output parameters, the ordinal position of the parameter in the procedure definition (in increasing parameter order, starting at 1). For a return value (if any), 0 is returned. For result-set columns, the ordinal position of the column in the result set, with the first column in the result set being number 1. If there are multiple result sets, column ordinal positions are returned in a driver-specific manner. |
| IS\_NULLABLE (ODBC 3.0) | 19 | Varchar | "NO" if the column does not include NULLs. "YES" if the column can include NULLs. This column returns a zero-length string if nullability is unknown. ISO rules are followed to determine nullability. An ISO SQL-compliant DBMS cannot return an empty string. The value returned for this column is different from the value returned for the NULLABLE column. (See the description of the NULLABLE column.) |

### Argument rules (from Arguments and Comments)

- **`CatalogName` is a literal value; `SchemaName`, `ProcName`, and
  `ColumnName` are string search patterns.** "*CatalogName* cannot contain a
  string search pattern." The Comments add: "The *SchemaName*, *ProcName*, and
  *ColumnName* arguments accept search patterns."
- **All four names may be null under effective `SQL_FALSE`.** Nothing in the
  Arguments section requires a name pointer; the `HY009` row applies only when
  effective `SQL_ATTR_METADATA_ID` is `SQL_TRUE`.
- **Empty string.** "an empty string ("") denotes those procedures that do not
  have catalogs" (`CatalogName`); "an empty string ("") denotes those
  procedures that do not have schemas" (`SchemaName`). For the pattern
  arguments, `""` matches only the empty name.
- **`SQL_ATTR_METADATA_ID` is implemented** at statement and connection scope
  (phase 5; `docs/test-specs/phase-5/sql-attributes.md`), default `SQL_FALSE`.
  "If it is SQL\_FALSE, *CatalogName* is an ordinary argument; it is treated
  literally, and its case is significant" (the same for the three pattern
  arguments); under `SQL_TRUE` all four are identifiers.
- **Result-set order.** "ordered by PROCEDURE\_CAT, PROCEDURE\_SCHEM,
  PROCEDURE\_NAME, and COLUMN\_TYPE."
- **Column order within a procedure.** "the name of the return value, the names
  of each parameter in the procedure invocation (in call order), and then the
  names of each column in the result set returned by the procedure (in column
  order)."
- **Result columns.** "Additional columns beyond column 19 (IS\_NULLABLE) can
  be defined by the driver." The nineteen columns are `PROCEDURE_CAT`,
  `PROCEDURE_SCHEM`, `PROCEDURE_NAME`, `COLUMN_NAME`, `COLUMN_TYPE`, `DATA_TYPE`,
  `TYPE_NAME`, `COLUMN_SIZE`, `BUFFER_LENGTH`, `DECIMAL_DIGITS`,
  `NUM_PREC_RADIX`, `NULLABLE`, `REMARKS`, `COLUMN_DEF`, `SQL_DATA_TYPE`,
  `SQL_DATETIME_SUB`, `CHAR_OCTET_LENGTH`, `ORDINAL_POSITION`, `IS_NULLABLE`, in
  that order.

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

`SQLProcedureColumns` is in that page's list of functions that support both
Unicode (W) and ANSI (A) versions: "**... SQLPrepare** **SQLPrimaryKeys**
**SQLProcedureColumns** **SQLProcedures** ...".

## Resolved decisions

These decisions are reference-derived (there is no capture for the wide
entrypoint) and follow the landed ANSI behavior unless the boundary differs.

### 1. `NameLength1..4` count `SQLWCHAR` units (16-bit words), not bytes

The function page defines each as "Length in characters of
\**CatalogName*/...". The Unicode page says that for "Unicode functions that
always return or take strings or length arguments, the arguments are passed as
count-of-characters", and that "Count-of-characters refers to ... the number of
WCHAR (16-bit words) for UNICODE functions." `SQLProcedureColumnsW` takes only
string/length arguments (no server length information and no opaque
transfer-size argument), so it is not the `SQLGetInfoW` count-of-bytes
exception. Therefore:

- Each `NameLengthN` is the `SQLWCHAR` count of the corresponding buffer,
  including or excluding the NUL as the application chooses (a positive length
  selects that many units; `SQL_NTS` scans to the NUL).
- A non-BMP character is a surrogate pair and counts as two units.
- The ANSI form counts bytes in the active code page (its `SQLCHAR` length).

Consequence for the ABI test: `ProcName` `usp_customers` with `NameLength3 ==
13` selects the one sample procedure. Had the length been interpreted as bytes,
only the first six or seven units (`usp_cu...`) would have been read (an
unknown procedure, zero rows). The schema/pattern steps separately prove the
patterns arrive decoded.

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

### 3. Null pointer versus empty string; no required name

The ANSI host's `read_filter` checks the pointer first:

```rust
if pointer.is_null() {
    return Ok(None);
}
```

so **a null name pointer ignores its `NameLength` entirely**, including a
negative value. A non-null pointer is read with its length: a positive 0 or an
`SQL_NTS` on an empty buffer yields the empty string. Unlike
`SQLPrimaryKeys`/`SQLStatistics`, `SQLProcedureColumns` has **no required name**:
all four may be null, and all-null is the unfiltered list. The wide form reuses
`read_wide_filter` for all four:

- `CatalogName`/`SchemaName`/`ProcName`/`ColumnName` null -> `None`
  (unconstrained), length ignored.
- A non-null pointer -> `Some(read_wide_string(pointer, i32::from(length)))`,
  with `DriverError::InvalidLength` -> `HY090`.

Semantics in the mock sample catalog: two `dbo` procedures (`usp_customers`,
`usp_orders`), each contributing one `@RETURN_VALUE` column row with a NULL
catalog and `SQL_RETURN_VALUE` (`COLUMN_TYPE` 5). The catalog is a literal
value; the sample has no catalog, so only a null catalog filter matches. The
schema, procedure, and column names are patterns.

- All four null -> the two sample rows, not an error.
- `ProcName` empty (`""`, length 0 or `SQL_NTS`) -> only the empty procedure
  name, so zero rows.
- `SchemaName`/`ColumnName`/`CatalogName` empty -> zero rows in the sample (see
  "Conflicts / pending").
- A null pointer with a negative `NameLength` succeeds (unconstrained); a
  non-null pointer with the same negative length is `HY090`.

### 4. Ordered argument reads

The ANSI operation is evaluated left to right: handle, connection, clear
diagnostics, open-cursor gate, then the four filters, then the environment and
the request. There is no required-name check between them. All length failures
post the same `HY090`, so the relative order among the four length checks is
**not observable**; what is observable is:

- `SQL_INVALID_HANDLE` (null, wrong-type, stale/freed, disconnected) precedes
  everything and carries no diagnostic.
- The open-cursor `24000` check precedes the filter reads, so an open cursor
  with a null filter or a negative length is `24000`, not `HY090`.
- The filter reads precede the `get_env` lookup (`08001`) and the request, so a
  bad length sends no `get_procedure_columns` frame.
- A null argument suppresses its own length error; a bad length on a non-null
  argument still yields `HY090`.

### 5. `HY009` under `SQL_ATTR_METADATA_ID = SQL_TRUE`

The reference's `HY009` rows require effective `SQL_ATTR_METADATA_ID` to be
`SQL_TRUE`. The attribute is implemented at statement and connection scope
(phase 5; the sidecar resolves statement setting, else connection setting, else
`SQL_FALSE`), so this wide fixture's captured `SQL_FALSE` default leaves all
four names nullable; under effective `SQL_TRUE` all four are identifiers and a
null pointer is `HY009` (`CatalogName` included because `SQL_CATALOG_NAME`
returns `"Y"`). Those paths are reference-derived phase-5 scenarios
(`procedure_columns_metadata_id_true_*`,
`wide_metadata_id_true_identifier_semantics`). The wide form mirrors ANSI.

### 6. Cursor state: an open cursor is `24000`, before any state change

The ANSI host checks `handles::lock(&stmt.result).is_some()` after clearing
diagnostics and before reading the filters. The reference's `24000` row covers
both "`SQLFetch` was called" and "`SQLFetch` had not been called"; the host
reports `24000` for any open cursor. The open cursor is not replaced or closed.
The wide form must apply the same check at the same point.

### 7. `SQLDisconnect` leaves a disconnected statement, not `08003`

`SQLDisconnect` invalidates the connection's live statement handles (D1), so a
call on a previously live statement is `SQL_INVALID_HANDLE`, never `08003`.
`08003` is not produced by `SQLProcedureColumns` in any reachable state (a
statement cannot be allocated without an open connection). The wide form
inherits this.

### 8. Result-set handling and truncation are unchanged

`SQLProcedureColumnsW` writes no application buffer. A successful call installs
the sidecar reply's nineteen-column `Result` and first `Page` through the same
`install_catalog_result` path as ANSI, so `SQLNumResultCols`, `SQLFetch`,
`SQLGetData`, `SQLBindCol`, `SQLDescribeCol`, `SQLColAttribute`, and
`SQLRowCount` read it exactly as they do after ANSI `SQLProcedureColumns`. The
columns, in order, are `PROCEDURE_CAT`, `PROCEDURE_SCHEM`, `PROCEDURE_NAME`,
`COLUMN_NAME`, `COLUMN_TYPE`, `DATA_TYPE`, `TYPE_NAME`, `COLUMN_SIZE`,
`BUFFER_LENGTH`, `DECIMAL_DIGITS`, `NUM_PREC_RADIX`, `NULLABLE`, `REMARKS`,
`COLUMN_DEF`, `SQL_DATA_TYPE`, `SQL_DATETIME_SUB`, `CHAR_OCTET_LENGTH`,
`ORDINAL_POSITION`, `IS_NULLABLE`. The reference explicitly permits additional
driver-defined columns beyond column 19; SQL Server's ANSI capture adds
`SS_DATA_TYPE` as column 20, which remains **reference-only** and is not part of
this host's or the mock's result set. Truncation is a `SQLGetData`/`SQLBindCol`
concern, not a `SQLProcedureColumnsW` concern; no `01004` is posted by this
function. Later pages are fetched through the existing `fetch` request keyed by
`(connection_id, statement_id)`.

### 9. Sidecar mapping is inherited unchanged

- The request is the existing `GetProcedureColumnsRequest`
  (`catalog`/`schema`/`proc`/`column` proto3-optional, `max_rows = PAGE_SIZE`)
  in the `get_procedure_columns = 32` frame; the wide form forwards the decoded
  UTF-16 filters to the same UTF-8 protobuf fields the ANSI form fills.
- A sidecar rejection is mapped from the operation reply's `sql_state` (empty ->
  `HY000`); the mock's `procedure-columns-fail` mode mirrors the other catalog
  failures.
- An unexpected response (not an `Operation`) is `HY000`.
- A transport failure is `08S01` and shuts the sidecar down.
- A successful reply installs the catalog result; a failure leaves the statement
  idle (`begin_catalog_call` already cleared the query, prepared state, result,
  and IRD before the request).
- `get_env` failing (environment token missing) is `08001`; this is a defensive
  path and is not staged.
- No protocol, sidecar, mock, or sample change is required: the backend already
  answers `get_procedure_columns`, and the width is a host-boundary concern.

### 10. `SQLGetFunctions` id

`SQL_API_SQLPROCEDURECOLUMNS` is **66** (`sdk/src/odbc/functions.rs`, line 132)
and is already `true`. The wide symbol shares id 66 with the ANSI symbol,
exactly as the other wide symbols share their ANSI ids. The supported bitmap and
the individual answers do not change; only the export count and the wide-id
comment in `test-harness/tests/connection_get_functions.rs` need updating.

### 11. Literal catalog versus pattern schema/procedure/column is backend-owned

The host forwards the four filters verbatim; the mock owns the matching. The
mock models the sample catalog as NULL, so any non-null `CatalogName` yields
zero rows and the literal-versus-pattern distinction for the catalog cannot be
positively staged. `SchemaName` `d%`, `ProcName` `usp_customer_`/`usp_%`, and
`ColumnName` `@RETURN%`/`@RETURN_VALU_` positively prove the pattern path, and
the ABI test asserts those result sets.

## Host behavior contract

`SQLProcedureColumnsW` mirrors ANSI `SQLProcedureColumns`; only the four name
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
5. **Read catalog, schema, proc, and column**, left to right, each with
   `read_wide_filter`: null -> `None`; otherwise `SQL_NTS` scans, a negative
   other than `SQL_NTS` -> `SQL_ERROR`/`HY090` (nothing written, no request),
   a positive length selects that many units. There is no required-name check.
6. **Environment.** Missing environment -> `SQL_ERROR`/`08001` (defensive).
7. **Begin the catalog call**: clear the prepared query, prior result, row
   count, and IRD (`stmt.begin_catalog_call()`).
8. **Request.** Send `GetProcedureColumnsRequest { connection_id,
   statement_id, catalog, schema, proc, column, max_rows: PAGE_SIZE }` through
   the existing `get_procedure_columns` frame; on success install `Result`/first
   `Page` (`install_catalog_result`); map a failure as in resolved decision 9.

The wide form forwards the decoded UTF-16 filters to the same UTF-8 protobuf
fields the ANSI form fills (`catalog`/`schema`/`proc`/`column` all optional), so
the backend's literal-catalog/pattern-value semantics and the mock's
`filtered_procedure_columns` are unchanged.

### SQLSTATEs this slice can produce

- **Produced by `SQLProcedureColumnsW`:** `HY090` (a non-null name pointer with
  a negative length other than `SQL_NTS`), `24000` (open cursor), and the
  inherited sidecar states `HY000`, `08S01` (plus a backend-supplied state such
  as `HYT00` in the `procedure-columns-fail` mock mode).
- **Return code only:** `SQL_INVALID_HANDLE` (null, wrong-type, stale/freed, or
  disconnected statement), with no diagnostic.
- **Defensive/inherited:** `08001` from the host's environment-unavailable
  mapping.
- **Not produced:** `01000`, `01004`, `40001`, `40003`, `HY001`, `HY008`,
  `HY009`, `HY010`, `HY013`, `HY117`, `HYC00`, `HYT01`, `IM001`, `IM017`, and
  `IM018` — no async, cancel, suspended-transaction, catalog-unsupported, or
  pattern-unsupported path exists in this host-local/sidecar-backed slice, and
  the fixture never sets `SQL_ATTR_METADATA_ID`, so `HY009` and the identifier
  path belong to the `SQL_TRUE` phase-5 scenarios rather than a wide row here.
  `SQL_STILL_EXECUTING` (a return code, not a SQLSTATE) is likewise never
  returned.

## Scenarios

No `ScenarioDefinition` is added: the sidecar channel already exists and is
captured through ANSI `SQLProcedureColumns` (`sql_procedure_columns_*`), and no
SQL Server capture exists for the wide entrypoint. Each row is a host/ABI test
scenario, classified for replay. All rows are exercised in
`sdk/abi-tests/tests/catalog.rs::procedure_columns_w_through_the_dll` (plus
`exports_all_entrypoints` for the export surface).

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `procedure_columns_w_all` | All four filters null return the nineteen reference columns and both sample rows (one `@RETURN_VALUE` row per procedure), row count `-1`, and clear diagnostics. | none / portable | ABI 1 |
| `procedure_columns_w_matches_ansi` | The wide call installs the same nineteen columns and the same rows as ANSI `SQLProcedureColumns`. | none / portable | ABI 2 |
| `procedure_columns_w_catalog_literal` | Non-null catalog filters (`flex_odbc_test`, `""`, `fl%`) are forwarded and match nothing in the NULL-catalog sample; null is unconstrained. | none / portable | ABI 3 |
| `procedure_columns_w_schema_pattern` | `SchemaName` `d%` matches both procedures and an unknown schema matches none, proving a search pattern. | none / portable | ABI 4 |
| `procedure_columns_w_proc_pattern` | `ProcName` `usp_customer_` and `usp_%` select one/two rows respectively; `""` and an unknown name select none. | none / portable | ABI 5 |
| `procedure_columns_w_column_pattern` | `ColumnName` `@RETURN%` and `@RETURN_VALU_` select both rows; an unknown column name selects none. | none / portable | ABI 6 |
| `procedure_columns_w_length_counts_wchar_units` | `ProcName` `usp_customers` with `NameLength3` 13 selects one row, pinning `SQLWCHAR`-unit counting (a byte reading reads `usp_cu...`, zero rows). | none / portable | ABI 7 |
| `procedure_columns_w_empty_string_vs_null` | Null is unconstrained (two rows); `""` (explicit 0 or `SQL_NTS`) matches only the empty name (zero rows) for each filter. | none / portable | ABI 8 |
| `procedure_columns_w_negative_name_length` | Each non-null name pointer with `-5` is `HY090`, installs nothing, and sends no request. | none / portable | ABI 9 |
| `procedure_columns_w_null_pointer_ignores_length` | Null catalog/schema/proc/column with negative lengths succeed and are unconstrained (two rows). | none / portable | ABI 10 |
| `procedure_columns_w_cursor_state_precedes_length` | An open cursor is `24000` even with a null filter or a negative length, and the cursor is untouched. | none / portable | ABI 11 |
| `procedure_columns_w_clears_prepared_state` | A successful wide catalog call clears the prepared query, so the next `SQLExecute` is `HY010`. | none / portable | ABI 12 |
| `procedure_columns_w_forwards_get_procedure_columns` | A successful call sends one `request get_procedure_columns` frame; a `HY090` call sends none. | none / portable | ABI 13 |
| `procedure_columns_w_sidecar_rejection` | A `procedure-columns-fail` rejection is mapped to its SQLSTATE (`HYT00`). | none / portable | ABI 14 |
| `procedure_columns_w_transport_failure` | A dead sidecar is `08S01`. | none / portable | ABI 15 |
| `procedure_columns_w_get_functions_id` | `SQLGetFunctions` reports id 66 supported for the ANSI/wide pair. | none / portable | ABI 16 |
| `procedure_columns_w_invalid_handles` | Null, DBC-as-STMT, freed, and post-disconnect statements are `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates invalid handles before the driver) | ABI 17 |
| `procedure_columns_w_export_surface` | `SQLProcedureColumnsW` is exported and listed in `sdk/abi-tests/exported-symbols.txt`; `exports_all_entrypoints` covers it. | none / portable | ABI surface |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change.

## Expected outcomes

The setup connects with `DSN=mock`; the mock's sample catalog has two `dbo`
procedures ordered by `(NULL catalog, dbo, name)`: `usp_customers` then
`usp_orders`, each contributing one `@RETURN_VALUE` column row. The nineteen
columns are `PROCEDURE_CAT`, `PROCEDURE_SCHEM`, `PROCEDURE_NAME`, `COLUMN_NAME`,
`COLUMN_TYPE`, `DATA_TYPE`, `TYPE_NAME`, `COLUMN_SIZE`, `BUFFER_LENGTH`,
`DECIMAL_DIGITS`, `NUM_PREC_RADIX`, `NULLABLE`, `REMARKS`, `COLUMN_DEF`,
`SQL_DATA_TYPE`, `SQL_DATETIME_SUB`, `CHAR_OCTET_LENGTH`, `ORDINAL_POSITION`,
`IS_NULLABLE`. Rows are read with ANSI `SQLGetData` (`SQL_C_CHAR` for the
character columns and `SQL_C_SLONG` for the numeric columns); NULL cells report
`SQL_NULL_DATA`.

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLProcedureColumnsW` | all four filters null | `SQL_SUCCESS` | — | 19 columns; 2 rows: `(NULL, dbo, usp_customers, @RETURN_VALUE, 5, 4, int, 10, 4, 0, 10, 0, NULL, NULL, 4, NULL, NULL, 0, NO)` then `(NULL, dbo, usp_orders, ...)`; row count `-1`; no diagnostic |
| `SQLProcedureColumns` (ANSI) | all four filters null | `SQL_SUCCESS` | — | identical 19 columns and two rows |
| `SQLProcedureColumnsW` | `CatalogName` `flex_odbc_test`, `""`, or `fl%`; other filters null | `SQL_SUCCESS` | — | 19 columns; no rows; row count 0 (sample catalog is NULL) |
| `SQLProcedureColumnsW` | `SchemaName` `d%`; other filters null | `SQL_SUCCESS` | — | 2 rows (pattern matches `dbo`) |
| `SQLProcedureColumnsW` | `SchemaName` `no_such_schema_xyz` | `SQL_SUCCESS` | — | no rows |
| `SQLProcedureColumnsW` | `ProcName` `usp_customers` | `SQL_SUCCESS` | — | 1 row (`usp_customers`) |
| `SQLProcedureColumnsW` | `ProcName` `usp_%` | `SQL_SUCCESS` | — | 2 rows |
| `SQLProcedureColumnsW` | `ProcName` `usp_customer_` | `SQL_SUCCESS` | — | 1 row (`usp_customers`; `_` is one character) |
| `SQLProcedureColumnsW` | `ProcName` `no_such_proc_xyz` | `SQL_SUCCESS` | — | no rows; row count 0 |
| `SQLProcedureColumnsW` | `ColumnName` `@RETURN%` or `@RETURN_VALU_` | `SQL_SUCCESS` | — | 2 rows |
| `SQLProcedureColumnsW` | `ColumnName` `no_such_column_xyz` | `SQL_SUCCESS` | — | no rows |
| `SQLProcedureColumnsW` | `ProcName` `usp_customers`, `NameLength3` 13 | `SQL_SUCCESS` | — | 1 row (WCHAR units; a byte reading would read `usp_cu...`) |
| `SQLProcedureColumnsW` | `ProcName` `""`, length 0 or `SQL_NTS` | `SQL_SUCCESS` | — | no rows |
| `SQLProcedureColumnsW` | `SchemaName` `""` or `CatalogName` `""`, length 0 | `SQL_SUCCESS` | — | no rows |
| `SQLProcedureColumnsW` | each non-null name pointer with `-5` | `SQL_ERROR` | `HY090` | nothing installed; no `get_procedure_columns` frame |
| `SQLProcedureColumnsW` | all names null with `NameLength1..4` `-5` | `SQL_SUCCESS` | — | 2 rows (null ignores length) |
| `SQLProcedureColumnsW` | open cursor, all filters null | `SQL_ERROR` | `24000` | open cursor untouched |
| `SQLProcedureColumnsW` | open cursor, `NameLength3` -5 | `SQL_ERROR` | `24000` | gate precedes `HY090` |
| `SQLProcedureColumnsW` | after `SQLPrepare`, all filters null | `SQL_SUCCESS` | — | catalog installed; prepared state cleared |
| `SQLExecute` | after the catalog call and `SQLCloseCursor` | `SQL_ERROR` | `HY010` | nothing executed |
| `SQLProcedureColumnsW` | `procedure-columns-fail`, state `HYT00` | `SQL_ERROR` | `HYT00` | mapped from the operation reply |
| `SQLProcedureColumnsW` | `die-after-connect` | `SQL_ERROR` | `08S01` | sidecar shut down |
| `SQLGetFunctions` | id 66 | `SQL_SUCCESS` | — | `SQL_TRUE` |
| `SQLProcedureColumnsW` | null / DBC-as-STMT / freed STMT / post-disconnect | `SQL_INVALID_HANDLE` | — | no diagnostic |

## Test plan

### `sdk/abi-tests/tests/catalog.rs::procedure_columns_w_through_the_dll`

Mirror `procedure_columns_through_the_dll` (line 8415) and the wide-filter
shape of `procedures_w_through_the_dll` (line 9867): the same
`CONFIG_ENV_LOCK`, temporary `driver.properties`, `mock_sidecar_path()`,
`library()`, and cleanup. Add:

- `type ProcedureColumnsWFn = unsafe extern "system" fn(SqlHandle, *mut u16,
  i16, *mut u16, i16, *mut u16, i16, *mut u16, i16) -> SqlReturn;` and resolve
  `b"SQLProcedureColumnsW\0"`.
- Reuse `wide(text) -> Vec<u16>`, `diagnostic_state` (line 986), and the
  existing ANSI `GetDiagRecFn`.
- Resolve the existing `AllocHandleFn`, `FreeHandleFn`, `SetEnvAttrFn`,
  `DriverConnectFn`, `DisconnectFn`, `ProcedureColumnsFn` (ANSI),
  `NumResultColsFn`, `DescribeColFn`, `FetchFn`, `GetDataFn`, `CloseCursorFn`,
  `RowCountFn`, `ExecDirectFn`, `PrepareFn`, `ExecuteFn`, and `GetFunctionsFn`.
- Set `MOCK_SIDECAR_REPORT` to a file in the temp dir for the frame-count step;
  the mock logs only `request get_procedure_columns` (it never echoes the filter
  values).

Setup: allocate the ENV, set `SQL_ATTR_ODBC_VERSION` to 3, allocate the DBC,
`SQLDriverConnect` with `DSN=mock;` (`SQL_NTS` -3, 128-byte output), allocate
one STMT, and use `wide(...)` buffers for the filters. A helper reads one row as
a 19-element array with ANSI `SQLGetData` (`SQL_C_CHAR` for columns 1–4, 7, 13,
14, 19 and `SQL_C_SLONG` for columns 5, 6, 8–12, 15–18); the NULL cells are
`PROCEDURE_CAT`, `REMARKS`, `COLUMN_DEF`, `SQL_DATETIME_SUB`, and
`CHAR_OCTET_LENGTH`.

1. **All null.** `SQLProcedureColumnsW(stmt, null, 0, null, 0, null, 0, null,
   0)` -> `SQL_SUCCESS`; `SQLNumResultCols` 19; `SQLDescribeCol` 1–19 reports
   the nineteen reference names (`SQL_WVARCHAR` for 1–4, 7, 14; `SQL_VARCHAR`
   for 13 and 19; `SQL_SMALLINT` for 5, 6, 10, 11, 12, 15, 16; `SQL_INTEGER`
   for 8, 9, 17, 18); `SQLRowCount` `-1`; `SQLFetch` `SQL_SUCCESS` and the
   helper reads the `usp_customers` row; the next `SQLFetch` `SQL_SUCCESS` reads
   the `usp_orders` row; the next `SQLFetch` is `SQL_NO_DATA`; ANSI
   `SQLGetDiagRec(stmt, 1, ...)` is `SQL_NO_DATA` (diagnostics cleared);
   `SQLCloseCursor` `SQL_SUCCESS`.
2. **ANSI parity.** ANSI `SQLProcedureColumns(stmt, null, 0, null, 0, null, 0,
   null, 0)` -> `SQL_SUCCESS`; read the same 19-column count and the same two
   rows; assert equality with step 1, then close.
3. **Catalog forwarded.** With the other three filters null, in turn pass
   `CatalogName` `wide("flex_odbc_test")` `SQL_NTS`, `wide("fl%")` `SQL_NTS`,
   and `wide("")` `NameLength1` 0 -> each `SQL_SUCCESS`, 19 columns, zero rows,
   `SQLFetch` `SQL_NO_DATA`, row count 0; close between calls. Null catalog
   returns the two rows again.
4. **Schema pattern.** With the other three filters null: `SchemaName`
   `wide("d%")`, `SQL_NTS` -> `SQL_SUCCESS`, two rows; `SchemaName`
   `wide("no_such_schema_xyz")` -> zero rows. Close between calls.
5. **Procedure pattern.** With the other three filters null: `ProcName`
   `wide("usp_customers")` -> one row `usp_customers`; `wide("usp_%")` -> two
   rows; `wide("usp_customer_")` -> one row `usp_customers` (`_` matches one
   character); `wide("no_such_proc_xyz")` -> zero rows; `wide("")` with length
   0 -> zero rows. Close between calls.
6. **Column pattern.** With the other three filters null: `ColumnName`
   `wide("@RETURN%")` -> two rows; `wide("@RETURN_VALU_")` -> two rows;
   `wide("no_such_column_xyz")` -> zero rows. Close between calls.
7. **WCHAR-unit length.** `ProcName` = `wide("usp_customers")`, `NameLength3`
   **13**, other filters null -> `SQL_SUCCESS`; exactly one row
   `usp_customers`. A byte reading would have consumed six or seven units
   (`usp_cu...`) and returned zero rows. Close.
8. **Empty string versus null.** In turn: `ProcName` `wide("")` with
   `NameLength3` 0 -> `SQL_SUCCESS`, zero rows; `ProcName` `wide("")` with
   `SQL_NTS` -> zero rows; `SchemaName` `wide("")` with `NameLength2` 0 ->
   zero rows; `CatalogName` `wide("")` with `NameLength1` 0 -> zero rows; each
   call closes its cursor. Then all-null filters -> two rows again (null is
   unconstrained); close so the statement is idle.
9. **Negative lengths.** For catalog, schema, proc, and column in turn, pass
   `-5` with a non-null `wide("x")` (or `wide("usp_customers")` for proc,
   `wide("@RETURN_VALUE")` for column) and the other three null -> `SQL_ERROR`,
   `diagnostic_state` `HY090`. The statement stays idle (`SQLNumResultCols` ->
   `SQL_ERROR`/`HY010`), proving nothing was installed. Capture the
   `request get_procedure_columns` line count before and after and assert it
   did not change.
10. **Null pointer ignores the length.** All four pointers null with
    `NameLength1..4` all `-5` -> `SQL_SUCCESS` and two rows; close.
11. **Cursor state precedes the filters.** ANSI `SQLExecDirect` a two-column
    select (`select customer_id, name from customers`, `SQL_NTS`) ->
    `SQL_SUCCESS` (cursor open, nothing fetched); `SQLProcedureColumnsW` with
    all filters null -> `SQL_ERROR`, `diagnostic_state` `24000`; repeat with
    `ProcName` `wide("usp_customers")` and `NameLength3` -5 ->
    `SQL_ERROR`/`24000`; `SQLNumResultCols` still 2 (the cursor is untouched).
    `SQLCloseCursor` -> `SQL_SUCCESS`.
12. **Prepared state cleared.** ANSI `SQLPrepare` the same select (`SQL_NTS`)
    -> `SQL_SUCCESS`; `SQLProcedureColumnsW` all-null -> `SQL_SUCCESS`;
    `SQLCloseCursor` -> `SQL_SUCCESS`; `SQLExecute` -> `SQL_ERROR`,
    `diagnostic_state` `HY010`.
13. **Frames.** With `MOCK_SIDECAR_REPORT` set, count lines equal to
    `"request get_procedure_columns"` before and after a successful wide call
    (+1) and after a `-5` proc-length call (+0). The mock does not echo the
    filter arguments; steps 3–6 are what prove the decoded filters reached the
    backend.
14. **Sidecar rejection.** Set `MOCK_SIDECAR_MODE=procedure-columns-fail` and
    `MOCK_SIDECAR_SQLSTATE=HYT00` **before** allocating a second ENV (the mock
    reads its mode at process start), connect a second DBC, allocate a second
    STMT, and call `SQLProcedureColumnsW` all-null -> `SQL_ERROR`,
    `diagnostic_state` `HYT00`. Free the second STMT/DBC/ENV and remove the two
    variables.
15. **Transport failure.** Set `MOCK_SIDECAR_MODE=die-after-connect`, allocate
    a third ENV, connect, allocate a STMT, and call -> `SQL_ERROR`,
    `diagnostic_state` `08S01`. Free the handles and remove the variable.
16. **Function id.** ANSI `SQLGetFunctions(dbc, 66, &mut supported)` ->
    `SQL_SUCCESS`, `supported == SQL_TRUE`; the id is shared by both symbols
    and the bitmap is unchanged.
17. **Invalid handles.** `SQLProcedureColumnsW(null, ...)` ->
    `SQL_INVALID_HANDLE`; `SQLProcedureColumnsW(dbc, ...)` (a DBC token passed
    as a statement handle) -> `SQL_INVALID_HANDLE`; allocate a second STMT,
    `SQLFreeHandle(STMT, ...)` -> `SQL_SUCCESS`, then call ->
    `SQL_INVALID_HANDLE`; finally `SQLDisconnect` the DBC and call on the
    still-live first STMT -> `SQL_INVALID_HANDLE`. No diagnostic is posted;
    these handles are invalid, so `SQLGetDiagRec` cannot be used to read one.

Cleanup: free the live statement only before disconnect (after disconnect the
handle is already invalid), free the DBC and ENV under the lock, and remove
`FLEX_ODBC_CONFIG`, `MOCK_SIDECAR_REPORT`, `MOCK_SIDECAR_MODE`, and
`MOCK_SIDECAR_SQLSTATE`.

### Export surface

- `sdk/abi-tests/exported-symbols.txt`: add `"SQLProcedureColumnsW"` beside
  `"SQLProcedureColumns"`. `sdk/abi-tests/tests/export_table.rs` compares the
  actual DLL export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` then covers the
  symbol; no separate test body is needed for
  `procedure_columns_w_export_surface`.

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

- `sdk/abi-tests/tests/catalog.rs::procedure_columns_through_the_dll` (line
  10417: the nineteen-column catalog, both sample rows, the literal catalog
  versus the schema/procedure/column patterns, the `HY090` negative length, the
  open-cursor `24000` gate, prepared-state clearing, and the invalid handles).
- `test-harness/tests/statement_procedure_columns.rs`: the SDK conformance test
  of record for the ANSI channel.
- Captured replay scenarios (unchanged): `sql_procedure_columns_all`,
  `sql_procedure_columns_catalog`,
  `sql_procedure_columns_catalog_no_match`,
  `sql_procedure_columns_catalog_percent_literal`,
  `sql_procedure_columns_schema`,
  `sql_procedure_columns_schema_pattern_percent`,
  `sql_procedure_columns_schema_no_match`, `sql_procedure_columns_proc`,
  `sql_procedure_columns_proc_pattern_percent`,
  `sql_procedure_columns_proc_pattern_underscore`,
  `sql_procedure_columns_proc_no_match`, `sql_procedure_columns_column`,
  `sql_procedure_columns_column_pattern_percent`,
  `sql_procedure_columns_column_pattern_underscore`,
  `sql_procedure_columns_column_no_match`,
  `sql_procedure_columns_null_vs_empty`, `sql_procedure_columns_open_cursor`,
  `sql_procedure_columns_after_prepare`,
  `sql_procedure_columns_then_metadata`,
  `sql_procedure_columns_then_fetch`,
  `sql_procedure_columns_after_disconnect`, plus the `dm` scenarios
  `sql_procedure_columns_negative_length`,
  `sql_procedure_columns_stale_handle`, and
  `sql_procedure_columns_null_handle`.

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, `SUPPORTED_CALLS`,
  and `KNOWN_CALLS` are unchanged; the replay runner keeps driving ANSI
  `SQLProcedureColumns` only (its `procedure_columns` mapping stays as it is).
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). The
  `replayable_scenarios_are_the_expected_set` list is unchanged.
- Every existing `sql_procedure_columns_*` scenario keeps its outcome: the
  twenty-one flex/portable ones (`all`, `catalog`, `catalog_no_match`,
  `catalog_percent_literal`, `schema`, `schema_pattern_percent`,
  `schema_no_match`, `proc`, `proc_pattern_percent`, `proc_pattern_underscore`,
  `proc_no_match`, `column`, `column_pattern_percent`,
  `column_pattern_underscore`, `column_no_match`, `null_vs_empty`,
  `open_cursor`, `after_prepare`, `then_metadata`, `then_fetch`,
  `after_disconnect`) replay green; the three `dm` ones (`negative_length`,
  `stale_handle`, `null_handle`) are never replayed. `SQLProcedureColumnsW`
  does not touch the capture or the ANSI result.
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `set_env_attr_invalid_attribute`, `connect_empty_connection_string`, and
  `diag_rec_iteration` are unchanged.
- The Power BI Import fixture does not probe `SQLProcedureColumnsW` (there is
  no `knownMissingFunctions` entry and no data-session step), so this change
  adds nothing to that fixture's replay set.
- Assertions: direct `assert_eq!` in the ABI test for the return code, the
  `SQLNumResultCols`/`SQLDescribeCol`/`SQLFetch`/`SQLGetData`/`SQLRowCount`
  result shape, the `SQLGetFunctions` answer, and untouched state;
  `diagnostic_state` for `HY090`, `24000`, `HY010`, `HYT00`, and `08S01`. No
  `step_matches` changes.

Per-scenario replay outcome (no capture scenario is added):

| Scenario | Oracle | Replay / portability |
|---|---|---|
| `procedure_columns_w_all` | ABI 1 | no replay (reference-derived ABI) |
| `procedure_columns_w_matches_ansi` | ABI 2 | no replay |
| `procedure_columns_w_catalog_literal` | ABI 3 | no replay |
| `procedure_columns_w_schema_pattern` | ABI 4 | no replay |
| `procedure_columns_w_proc_pattern` | ABI 5 | no replay |
| `procedure_columns_w_column_pattern` | ABI 6 | no replay |
| `procedure_columns_w_length_counts_wchar_units` | ABI 7 | no replay |
| `procedure_columns_w_empty_string_vs_null` | ABI 8 | no replay |
| `procedure_columns_w_negative_name_length` | ABI 9 | no replay |
| `procedure_columns_w_null_pointer_ignores_length` | ABI 10 | no replay |
| `procedure_columns_w_cursor_state_precedes_length` | ABI 11 | no replay |
| `procedure_columns_w_clears_prepared_state` | ABI 12 | no replay |
| `procedure_columns_w_forwards_get_procedure_columns` | ABI 13 | no replay |
| `procedure_columns_w_sidecar_rejection` | ABI 14 | no replay |
| `procedure_columns_w_transport_failure` | ABI 15 | no replay |
| `procedure_columns_w_get_functions_id` | ABI 16 | no replay |
| `procedure_columns_w_invalid_handles` | ABI 17 | no replay (dm reference-only) |
| `procedure_columns_w_export_surface` | `exports_all_entrypoints` | no replay |

## Shared-file updates (coder)

Numbers recomputed from the tree on this branch; do not copy them from the
brief.

- `sdk/abi-tests/exported-symbols.txt`: add `"SQLProcedureColumnsW"` after
  `"SQLProcedureColumns"`. `sdk/abi-tests/tests/export_table.rs` compares the
  actual DLL export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` then covers the
  symbol. Add
  `ProcedureColumnsWFn` (beside `ProcedureColumnsFn`, line 324) and
  `procedure_columns_w_through_the_dll`.
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/developer/conformance-matrix.md`: title "the 77 exports" -> "the 78 exports"
  (line 1); remove "ANSI only." from the `SQLProcedureColumns` row (line 89)
  and add a `SQLProcedureColumnsW` row after it with UTF-16LE filters,
  `SQLWCHAR`-counted `NameLength1..4`, a literal catalog and pattern
  schema/procedure/column forwarded verbatim, all four names nullable under
  the `SQL_FALSE` default (`SQL_TRUE` identifiers and null `HY009` per the
  phase-5 attribute spec), a null pointer as the unconstrained filter with its
  length ignored and `""`
  matching only the empty name, a negative length other than `SQL_NTS` on a
  non-null pointer as `HY090`, the open-cursor `24000` gate before the filter
  reads, the identical nineteen-column result set, and the inherited
  `HYT00`/`HY000`/`08S01` mapping; reference-derived, ABI
  `procedure_columns_w_through_the_dll`. Extend the no-capture note (line 131)
  from twenty-six to twenty-seven wide entrypoints and name
  `SQLProcedureColumnsW` (line 136); add it to the `SQLWCHAR`-unit list (line
  148).
- `docs/handoff.md`: "77 exports" -> 78 (line 29); add `SQLProcedureColumnsW`
  to the surface list (line 33) and to the wide lists (lines 38 and 40–45);
  change "twenty-six Phase 5 wide entrypoints" to twenty-seven (line 40). The
  remaining W-list wording (descriptor record form and the procedure/privilege
  catalog forms, lines 46–48 and 57–61) still denotes `SQLSetDescRecW` and
  `SQLTablePrivilegesW`; leave it. The replay counts are unchanged.
- `DEVELOPMENT.md`: "the 77 exports" -> 78 (line 212); the ABI test row `54`
  -> `55` (line 180); add `SQLProcedureColumnsW` to the `ffi/statement.rs`
  export list (line 82) and change the description that names "the ANSI
  `SQLProcedureColumns`" (line 96) to "`SQLProcedureColumns` (with its wide
  `SQLProcedureColumnsW`)".
- `docs/archive/roadmap.md`: Phase 5 ledger line (line 734) — add
  `SQLProcedureColumnsW` to the landed wide list; the remaining W-list now
  names the descriptor record form (`SQLSetDescRecW`) and `SQLTablePrivilegesW`.
- `sdk/src/odbc/ffi/mod.rs`: add `SQLProcedureColumnsW` to the `statement`
  re-export list (line 42).
- `sdk/src/odbc/functions.rs`: **no change.** `SQL_API_SQLPROCEDURECOLUMNS`
  (66) covers both symbols and is already `true` (line 132).
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 53)`. Update the comment (lines 151–155) to "78
  exported symbols over 51 supported ids (the twenty-seven W symbols share ids
  6, 7, 8, 11, 17, 19, 21, 40, 41, 45, 47, 53, 54, 60, 62, 65, 66, 67, 1007,
  1008, 1009, 1010, 1011, 1014, 1016, 1017, and 1020)".
- `sdk/src/odbc/ffi/statement.rs`: add `SQLProcedureColumnsW` beside the ANSI
  entrypoint under `guard_with_handle` + the same
  handle/connection/cursor/filter order. Prefer factoring the shared flow out
  of `procedure_columns` the way `tables(...)`/`columns(...)` serve both forms,
  with a `wide` flag selecting `read_wide_filter`. There is no required-name
  check: all four reads are null-tolerant. Reuse
  `handles::ProcedureColumnFilters`, the existing `get_procedure_columns`
  request (field 32), `begin_catalog_call`, and `install_catalog_result`. No
  protocol change.
- The mock and the CSV samples: **no change.** They already answer
  `get_procedure_columns` and expose the sample procedure-column catalog; the
  width is a host-boundary concern only.
- `.claude/rules/odbc-behavior.md` and `.claude/rules/wire-protocol.md`:
  **architect-owned.** The `SQLProcedureColumns` bullet and the wide count/list
  are stale after this slice; when permitted, add `SQLProcedureColumnsW`
  (UTF-16LE filters, `SQLWCHAR`-counted `NameLength1..4`, literal catalog and
  pattern schema/procedure/column, all names nullable, negative other than
  `SQL_NTS` `HY090`, open-cursor gate first, the nineteen-column result set)
  and the wide count/list; `get_procedures` and `get_procedure_columns` belong
  in the wire-protocol envelope list.

## Conflicts / pending

- **No SQL Server capture exists** for `SQLProcedureColumnsW`; the ANSI
  `sql_procedure_columns_*` captures and the direct-FFI ABI test are the only
  oracle. The SQL Server ANSI driver exports no W entrypoint and CI has no SQL
  Server, so no capture is possible for the wide form; the capture-based replay
  set is unchanged.
- **The function page is silent on the null-pointer rule for all four names.**
  The Arguments section states only the empty-string, pattern, and metadata-id
  rules; the landed ANSI host (`read_filter`) defines a null pointer as the
  unconstrained filter. The wide form mirrors ANSI; this is a documented
  reference gap, not a capture conflict.
- **`HY009` is not staged in this wide fixture.** The reference's `HY009` rows
  require effective `SQL_ATTR_METADATA_ID = SQL_TRUE`; the fixture leaves the
  implemented attribute at its `SQL_FALSE` default, so all four names may be
  null here. The `SQL_TRUE` paths are reference-derived phase-5 scenarios.
- **`HY090` is DM-produced but the host produces it in the direct-FFI test.**
  The reference marks "(DM)"; the direct-FFI wide test calls the DLL, so the
  host returns the same `SQL_ERROR`/`HY090` (the same producer difference the
  ANSI captures already document). This is not a behavior conflict.
- **The catalog's literal-versus-pattern distinction cannot be positively
  staged.** The mock models the sample catalog as NULL, so every non-null
  `CatalogName` (literal or `%`) yields zero rows. The schema/procedure/column
  pattern steps prove the pattern path; the literal catalog is
  reference-derived.
- **Schema, procedure, and column matching are backend-owned.** The mock uses
  the same `like` matcher for all three pattern arguments, so `d%`,
  `usp_customer_`, and `@RETURN%` match the sample rows; the reference's
  "`""` denotes procedures without a schema" is not positively staged (the
  sample procedures have a schema), matching the `SQLStatisticsW`/`SQLProceduresW`
  precedent.
- **The mock cannot echo catalog filter arguments.** `MOCK_SIDECAR_REPORT` logs
  only `request get_procedure_columns`, so no ABI step asserts the forwarded
  string bytes. The pattern, empty/null, catalog, and unit-count steps prove
  the decoded filters reached the backend through their result sets.
- **Non-ASCII filters cannot be positively staged.** The sample procedure and
  column names are ASCII, so a non-ASCII filter yields an empty result and
  cannot prove exact code-point round-tripping. The ABI test asserts ASCII text
  and unit counts; the UTF-16 decode itself is covered by
  `strings.rs::wide_non_ascii_round_trips`.
- **SQL Server's captured result set has a driver-defined column 20.** The ANSI
  capture records `SS_DATA_TYPE` as column 20; the reference permits additional
  columns beyond column 19. It remains reference-only, and the mock and the ABI
  test use the nineteen reference columns. Not a conflict.
- **A malformed but successful catalog reply is still `HY000`-deferred**
  (`docs/archive/deferred.md`, 2026-12-03, open). There is no mock mode for it; the
  wide form inherits the ANSI gap and is not tested for it here.
- **The `HY090` "maximum length exceeded" row is unreachable** through
  `SQLSMALLINT` lengths (resolved decision 2) and is not tested.
- **Captured rows are not portable.** SQL Server returns its own catalog,
  schemas (`dbo`/`sys`), `name;group` procedure identifiers, its own
  `COLUMN_TYPE`/`DATA_TYPE` values, and `PROCEDURE_TYPE`. The ABI test pins only
  the mock's sample catalog rows; no capture value is matched.
- **The `.claude/rules` catalog-function lists are stale** after ANSI
  `SQLProcedureColumns` (`docs/archive/deferred.md`, 2026-12-06, open). The rule files
  are architect-owned; this spec records the needed update instead of editing
  them.
