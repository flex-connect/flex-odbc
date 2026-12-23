# SQLProcedureColumns (Phase 5)

## Reference

- [SQLProcedureColumns function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprocedurecolumns-function?view=sql-server-ver17)
  — syntax, the four arguments and their lengths, the `HY009`/`HY090`
  argument rules, the literal-catalog versus search-pattern rules, the ordering,
  and the 19-column result set.
- [Arguments in Catalog Functions](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/arguments-in-catalog-functions?view=sql-server-ver17)
  — `SQL_ATTR_METADATA_ID` `SQL_FALSE` (the default) makes `CatalogName` an
  ordinary literal argument and `SchemaName`/`ProcName`/`ColumnName` pattern
  value arguments; `SQL_TRUE` makes all four identifiers.
- `um/sql.h` and `um/sqlext.h` (Windows SDK 10.0.26100.0) — `SQL_NTS` (-3) and
  the ANSI entrypoint signature.

ANSI `SQLProcedureColumns` only. `SQLProcedureColumnsW` is a **separate later
Phase 5 PR** and is out of scope for this slice; this fixture adds no wide
export. The ANSI form lands first, the same
`SQLForeignKeys`/`SQLStatistics`/`SQLProcedures` ANSI-before-wide precedent.

## Reference digest

Verbatim from the page above. Do not paraphrase.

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

## Scope of this slice

`SQLProcedureColumns` is **sidecar-backed**, like `SQLTables`/`SQLColumns`/
`SQLPrimaryKeys`/`SQLForeignKeys`/`SQLStatistics`/`SQLProcedures`: the backend
owns the procedure catalog and the pattern semantics, the host forwards the
four filters verbatim, and the backend returns the rows. The SQL Server capture
is the oracle only for the call's **shape**: return codes, `SQLSTATE`s, the
literal-catalog versus search-pattern rules, NULL/empty behavior, sequence
rules, and the result-set columns. The captured row values (the SQL Server
catalog `flex_odbc_test`, the `dbo` schema, the `name;group` procedure
identifiers, the `@RETURN_VALUE` column name, `COLUMN_TYPE` 5, the `int`
type codes, and the row counts) are **backend-specific and reference-only**; no
scenario matches `result` and the fixture never pins a row value.

### Argument rules

- `CatalogName` is a **literal value argument**, not a string search pattern.
  A null pointer leaves the catalog unconstrained; `""` denotes procedures
  without a catalog.
- `SchemaName`, `ProcName`, and `ColumnName` are **string search patterns**; a
  null pointer leaves that dimension unconstrained and `""` matches only the
  empty name. `%` matches any string and `_` matches one character.
- `SQL_ATTR_METADATA_ID` is supported at statement and connection scope (phase
  5; `docs/test-specs/phase-5/sql-attributes.md`); the captured scenarios leave
  it at its `SQL_FALSE` default (the sidecar resolves statement setting, else
  connection setting, else `SQL_FALSE`), so the names are ordinary arguments
  and all four may be null. Under effective `SQL_TRUE`, all four are
  identifiers: a null pointer is `HY009` (`CatalogName` included because
  `SQL_CATALOG_NAME` returns `"Y"`), nondelimited text is folded uppercase
  with trailing spaces removed and case-insensitive matching, a `"`-delimited
  string is literal between the delimiters, and `%`/`_` are literal. The
  identifier scenarios are `procedure_columns_metadata_id_true_*` in the
  phase-5 attribute spec — no capture.
- A negative name length other than `SQL_NTS` with a non-null name is
  `HY090` (DM).
- An open cursor is `SQL_ERROR`/`24000` checked before any state change; the
  open cursor is not replaced or closed.

### Empty catalog decision

The reference is explicit that an empty `CatalogName` denotes procedures
without a catalog:

- Arguments, *CatalogName*: "If a driver supports catalogs for some procedures
  but not for others, such as when the driver retrieves data from different
  DBMSs, an empty string ("") denotes those procedures that do not have
  catalogs. *CatalogName* cannot contain a string search pattern."
- Result column `PROCEDURE_CAT`: "Procedure catalog name; NULL if not
  applicable to the data source. If a driver supports catalogs for some
  procedures but not for others, such as when the driver retrieves data from
  different DBMSs, it returns an empty string ("") for those procedures that
  do not have catalogs."
- [Ordinary Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/ordinary-arguments?view=sql-server-ver17):
  "When a catalog function string argument is an ordinary argument, it is
  treated as a literal string. ... If an ordinary argument is set to a null
  pointer and the argument is not a required argument, the argument's behavior
  is driver-dependent."

Decision (architect): `CatalogName` is an ordinary literal argument and `""`
denotes procedures that do not have a catalog, so an empty filter matches a
backend row whose `PROCEDURE_CAT` is absent (NULL or empty). Null is
unconstrained; any other literal matches only an equal catalog name. The CSV
sample catalog has no catalog (`PROCEDURE_CAT` NULL), so `CatalogName=""` must
select both sample procedures, while `"flex_odbc_test"` and `"fl%"` still
select none. SQL Server's capture of `""` returns `SQL_SUCCESS` with zero rows
because every SQL Server procedure has a catalog; that is consistent with the
rule (there are no catalog-less procedures there), and row counts are
reference-only and never matched. `SchemaName` remains a search pattern: `""`
matches only the empty schema, so it still returns no rows (the sample schema
is `"dbo"`).

### Result-set columns (reference)

Exactly the reference's 19 columns, in this order: `PROCEDURE_CAT`,
`PROCEDURE_SCHEM`, `PROCEDURE_NAME`, `COLUMN_NAME`, `COLUMN_TYPE`, `DATA_TYPE`,
`TYPE_NAME`, `COLUMN_SIZE`, `BUFFER_LENGTH`, `DECIMAL_DIGITS`,
`NUM_PREC_RADIX`, `NULLABLE`, `REMARKS`, `COLUMN_DEF`, `SQL_DATA_TYPE`,
`SQL_DATETIME_SUB`, `CHAR_OCTET_LENGTH`, `ORDINAL_POSITION`, `IS_NULLABLE`. The
reference permits additional driver-defined columns **beyond column 19**; SQL
Server adds `SS_DATA_TYPE` as column 20 (reference-only, capture below). The
host installs the backend's `Result` unchanged, so a backend supplies the
columns it defines and the host adds none.

### Host behavior to pin

- A negative name length other than `SQL_NTS` with a non-null name is
  `HY090` (reference DM).
- Under the baseline's effective `SQL_FALSE`, all four filters may be null;
  under effective `SQL_TRUE` the sidecar answers a null identifier with
  `HY009` (`procedure_columns_metadata_id_true_null_identifiers`).
- An open cursor is `SQL_ERROR`/`24000` checked before any state change; the
  open cursor is not replaced or closed.
- A successful call installs the reply's `Result`/`Page` and opens a cursor,
  clears prepared state (a following `SQLExecute` is `HY010`), and later
  metadata/fetch read the catalog IRD/page.
- A stale or disconnected handle is `SQL_INVALID_HANDLE` (D1); a null handle is
  DM-screened and never reaches the driver.

### Implementation approach (the coder's contract)

- **Wire request.** Add `GetProcedureColumnsRequest` with `connection_id`,
  `statement_id`, proto3-optional `catalog`/`schema`/`proc`/`column`, plus
  `max_rows = PAGE_SIZE` (500). Field presence is the null-pointer distinction
  for each of the four names; a zero-length string stays present and distinct.
  The next free envelope request entry is `get_procedure_columns = 32` (31 is
  `get_procedures`, 30 is `cancel`).
- **Reply and follow-up pages.** The backend answers with the existing
  `OperationResponse` `Result`/`Page` shape (the reference columns, ordered by
  `PROCEDURE_CAT`, `PROCEDURE_SCHEM`, `PROCEDURE_NAME`, `COLUMN_TYPE`). Later
  pages reuse the existing `fetch` request, keyed by
  `(connection_id, statement_id)`.
- **Host.** Validate the statement handle and connection state, run the
  `24000` open-cursor gate, reject a negative name length (other than
  `SQL_NTS`) with `HY090`, forward the four filters verbatim (no host-side
  matching), install the returned `Result`/`Page` on the statement and open a
  cursor, and **clear any prepared state**. A stale/disconnected statement is
  `SQL_INVALID_HANDLE`.
- **Errors.** A transport failure is `08S01` with the sidecar shut down; an
  unexpected or malformed reply is `HY000`; a backend rejection is mapped from
  the operation reply.

### Capture helper

`tools/sqlserver-baseline/Scenarios/ProcedureColumnsScenarios.cs`
(`Scenarios.ProcedureColumns`) is appended to `Catalog.All` after
`Scenarios.Procedures`, keeping the checked-in JSON insertion-only.
`ScenarioContext.GetProcedureColumns` records each filter's kind in the step
args:

- `catalog`/`schema`/`proc`/`column`: `"null"`, `"nts"`, or `"explicit"`.
- `<name>Text`: the ANSI text for the non-null kinds (an empty string is
  recorded as `""`, distinct from a null pointer).
- `<name>Length`: the character count for the `"explicit"` kind only.

On success the helper reads the result set with
`SQLNumResultCols`/`SQLDescribeCol`/`SQLFetch`/`SQLGetData` in the `Run`
customize hook, outside the recorded steps. It stores `columnCount`, the
returned column definitions, the total `rowCount`, and rows whose
`PROCEDURE_NAME` is one of the baseline's two procedures, with the 19 reference
fields. Those values are reference-only and never matched. Scenarios that
exercise the cursor pass `readResult: false`.

No new data fixture is added. `DataLoader.CreateProcedures` already creates
`dbo.usp_customers` and `dbo.usp_orders`; both are parameterless, so SQL Server
reports one `@RETURN_VALUE` row each and no result-set columns. That already
exercises the `SQL_RETURN_VALUE` code and the type/size/`IS_NULLABLE` columns;
adding a parameterized probe procedure would change the existing
`sql_procedures_*` reference-only total row counts without any scenario that
matches a row value, so this fixture adds none.

## Scenarios

All scenarios live in `tools/sqlserver-baseline/Scenarios/ProcedureColumnsScenarios.cs`
(`Scenarios.ProcedureColumns`).

- `sql_procedure_columns_all` — all four filters null: every procedure column
  in the requested range.
- `sql_procedure_columns_catalog` — `CatalogName` `"flex_odbc_test"`
  (`SQL_NTS`), rest null: the loaded database's procedure columns.
- `sql_procedure_columns_catalog_no_match` — `CatalogName`
  `"no_such_catalog_xyz"`: a successful, empty result set.
- `sql_procedure_columns_catalog_empty` — `CatalogName` `""`: the ordinary
  literal that denotes procedures without a catalog. SQL Server gives every
  procedure a catalog, so the capture is a successful empty result; the sample
  backends report a NULL `PROCEDURE_CAT`, where `""` selects their procedures.
  Row counts are reference-only and never matched.
- `sql_procedure_columns_catalog_percent_literal` — `CatalogName` `"fl%"`:
  literal, not a search pattern, so a successful empty result.
- `sql_procedure_columns_schema` — `SchemaName` `"dbo"`: the sample schema's
  procedure columns.
- `sql_procedure_columns_schema_pattern_percent` — `SchemaName` `"d%"`: `%` is
  a wildcard, so it matches `dbo`.
- `sql_procedure_columns_schema_no_match` — `SchemaName`
  `"no_such_schema_xyz"`: a successful, empty result set.
- `sql_procedure_columns_proc` — `ProcName` `"usp_customers"` (`SQL_NTS`): one
  procedure's columns.
- `sql_procedure_columns_proc_pattern_percent` — `ProcName` `"usp_%"`: `%`
  matches the rest of both procedure names.
- `sql_procedure_columns_proc_pattern_underscore` — `ProcName` `"usp_customer_"`:
  `_` matches the final `s`, selecting only `usp_customers`.
- `sql_procedure_columns_proc_no_match` — `ProcName` `"no_such_proc_xyz"`: a
  successful, empty result set.
- `sql_procedure_columns_column` — `ProcName` `"usp_customers"` and
  `ColumnName` `"@RETURN_VALUE"`: the matching column row.
- `sql_procedure_columns_column_pattern_percent` — `ColumnName` `"@RETURN%"`:
  `%` matches the rest of the column name.
- `sql_procedure_columns_column_pattern_underscore` — `ColumnName`
  `"@RETURN_VALU_"`: `_` matches the final `E`.
- `sql_procedure_columns_column_no_match` — `ColumnName`
  `"no_such_column_xyz"`: a successful, empty result set.
- `sql_procedure_columns_null_vs_empty` — all-null filters (the unfiltered
  list), then `SQLCloseCursor`, then `ProcName` `""` (successful empty): null
  vs empty.
- `sql_procedure_columns_negative_length` — `ProcName` `"usp_customers"` with an
  explicit `NameLength3` of `-5`: `HY090`.
- `sql_procedure_columns_open_cursor` — `SQLExecDirect` a SELECT (cursor open,
  no fetch), then call: `24000`.
- `sql_procedure_columns_after_prepare` — prepare a SELECT, call,
  `SQLCloseCursor`, `SQLExecute`: shows the prepared state was cleared
  (`HY010`).
- `sql_procedure_columns_then_metadata` — call (cursor left untouched), then
  `SQLNumResultCols` and `SQLDescribeCol` on the 19 reference columns.
- `sql_procedure_columns_then_fetch` — call (cursor left untouched), then
  `SQLFetch` and `SQLGetData` for column 1.
- `sql_procedure_columns_after_disconnect` — `SQLDisconnect` then call: D1
  invalidation (`SQL_INVALID_HANDLE`).
- `sql_procedure_columns_stale_handle` — `SQLFreeHandle(STMT)` then call:
  DM-screened use after free.
- `sql_procedure_columns_null_handle` — `SQLProcedureColumns(NULL, ...)`:
  DM-screened.

## Expected outcomes

Captured from the SQL Server ODBC driver through the Windows Driver Manager.
`Match` is the fixture's matcher policy; `result` is never matched.

| Scenario | Call | Return | SQLSTATE | Match | Classification |
|---|---|---|---|---|---|
| `sql_procedure_columns_all` | `SQLProcedureColumns` (all null) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedure_columns_catalog` | `SQLProcedureColumns` (`flex_odbc_test`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedure_columns_catalog_no_match` | `SQLProcedureColumns` (bad catalog) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedure_columns_catalog_empty` | `SQLProcedureColumns` (`""` catalog) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedure_columns_catalog_percent_literal` | `SQLProcedureColumns` (`fl%`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedure_columns_schema` | `SQLProcedureColumns` (`dbo`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedure_columns_schema_pattern_percent` | `SQLProcedureColumns` (`d%`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedure_columns_schema_no_match` | `SQLProcedureColumns` (bad schema) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedure_columns_proc` | `SQLProcedureColumns` (`usp_customers`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedure_columns_proc_pattern_percent` | `SQLProcedureColumns` (`usp_%`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedure_columns_proc_pattern_underscore` | `SQLProcedureColumns` (`usp_customer_`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedure_columns_proc_no_match` | `SQLProcedureColumns` (bad proc) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedure_columns_column` | `SQLProcedureColumns` (`@RETURN_VALUE`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedure_columns_column_pattern_percent` | `SQLProcedureColumns` (`@RETURN%`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedure_columns_column_pattern_underscore` | `SQLProcedureColumns` (`@RETURN_VALU_`) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedure_columns_column_no_match` | `SQLProcedureColumns` (bad column) | `SQL_SUCCESS` | — | return | flex / portable |
| `sql_procedure_columns_null_vs_empty` | `SQLProcedureColumns` (all null) | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLCloseCursor` | `SQL_SUCCESS` | — | return | |
| | `SQLProcedureColumns` (`""` proc) | `SQL_SUCCESS` | — | return | |
| `sql_procedure_columns_negative_length` | `SQLProcedureColumns` (`NameLength3` -5) | `SQL_ERROR` | `HY090` | return, sql_state | flex / dm |
| `sql_procedure_columns_open_cursor` | `SQLExecDirect` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLProcedureColumns` | `SQL_ERROR` | `24000` | return, sql_state | |
| `sql_procedure_columns_after_prepare` | `SQLPrepare` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLProcedureColumns` | `SQL_SUCCESS` | — | return | |
| | `SQLCloseCursor` | `SQL_SUCCESS` | — | return | |
| | `SQLExecute` | `SQL_ERROR` | `HY010` | return, sql_state | |
| `sql_procedure_columns_then_metadata` | `SQLProcedureColumns` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLNumResultCols` | `SQL_SUCCESS` | — | return | |
| | `SQLDescribeCol` 1–19 | `SQL_SUCCESS` | — | return | |
| `sql_procedure_columns_then_fetch` | `SQLProcedureColumns` | `SQL_SUCCESS` | — | return | flex / portable |
| | `SQLFetch` | `SQL_SUCCESS` | — | return | |
| | `SQLGetData` col 1 | `SQL_SUCCESS` | — | return | |
| `sql_procedure_columns_after_disconnect` | `SQLDisconnect` | `SQL_SUCCESS` | — | return, sql_state | flex / portable |
| | `SQLProcedureColumns` | `SQL_INVALID_HANDLE` | — | return, sql_state | |
| `sql_procedure_columns_stale_handle` | `SQLFreeHandle(STMT)` | `SQL_SUCCESS` | — | return | flex / dm |
| | `SQLProcedureColumns` | `SQL_INVALID_HANDLE` | — | return | |
| `sql_procedure_columns_null_handle` | `SQLProcedureColumns(NULL, ...)` | `SQL_INVALID_HANDLE` | — | return | flex / dm |

Captured values recorded for reference only (never matched):

| Scenario | Captured result |
|---|---|
| `sql_procedure_columns_all`, `sql_procedure_columns_catalog`, `sql_procedure_columns_null_vs_empty` (all null) | 20 columns; 9150 rows (the two baseline procedures plus the `sys`-schema system procedures); the kept rows are `usp_customers;1`/`usp_orders;1` `@RETURN_VALUE` |
| `sql_procedure_columns_catalog_no_match`, `sql_procedure_columns_catalog_percent_literal`, `sql_procedure_columns_schema_no_match`, `sql_procedure_columns_proc_no_match`, `sql_procedure_columns_column_no_match` | 20 columns; 0 rows |
| `sql_procedure_columns_catalog_empty` | 20 columns; 0 rows (SQL Server gives every procedure a catalog, so no row has a NULL/empty `PROCEDURE_CAT`; row counts are backend-specific and never matched) |
| `sql_procedure_columns_schema`, `sql_procedure_columns_schema_pattern_percent`, `sql_procedure_columns_proc_pattern_percent` | 20 columns; 2 rows (the sample pair) |
| `sql_procedure_columns_proc`, `sql_procedure_columns_proc_pattern_underscore`, `sql_procedure_columns_column`, `sql_procedure_columns_column_pattern_percent`, `sql_procedure_columns_column_pattern_underscore` | 20 columns; 1 row (`usp_customers;1` `@RETURN_VALUE`) |
| `sql_procedure_columns_null_vs_empty` (`""` proc) | 20 columns; 0 rows |
| `sql_procedure_columns_negative_length` | `[Microsoft][ODBC Driver Manager] Invalid string or buffer length` |
| `sql_procedure_columns_open_cursor` | `[Microsoft][ODBC SQL Server Driver]Invalid cursor state` |
| `sql_procedure_columns_after_prepare` | `SQLExecute` `HY010` (message not matched) |
| `sql_procedure_columns_then_metadata` | `SQLNumResultCols` 20; `SQLDescribeCol` 1–19 all `SQL_SUCCESS` |
| `sql_procedure_columns_then_fetch` | first row column 1 is `flex_odbc_test` |
| `sql_procedure_columns_after_disconnect`, `sql_procedure_columns_stale_handle`, `sql_procedure_columns_null_handle` | `SQL_INVALID_HANDLE`, origin `dm` |

Captured result-set columns (all reference-only): columns 1–19 match the
reference names in order; SQL Server adds `SS_DATA_TYPE` as column 20
(`SQL_TINYINT`). `PROCEDURE_CAT`/`PROCEDURE_SCHEM`/`PROCEDURE_NAME`/
`COLUMN_NAME`/`TYPE_NAME`/`COLUMN_DEF` are `SQL_WVARCHAR`; `COLUMN_TYPE`/
`DATA_TYPE`/`DECIMAL_DIGITS`/`NUM_PREC_RADIX`/`NULLABLE`/`SQL_DATA_TYPE`/
`SQL_DATETIME_SUB` are `SQL_SMALLINT`; `COLUMN_SIZE`/`BUFFER_LENGTH`/
`CHAR_OCTET_LENGTH`/`ORDINAL_POSITION` are `SQL_INTEGER`; `REMARKS`/
`IS_NULLABLE` are `SQL_VARCHAR`. Captured row shape: `PROCEDURE_CAT`
`flex_odbc_test`, `PROCEDURE_SCHEM` `dbo`, `PROCEDURE_NAME`
`usp_customers;1`/`usp_orders;1`, `COLUMN_NAME` `@RETURN_VALUE`,
`COLUMN_TYPE` `5` (`SQL_RETURN_VALUE`), `DATA_TYPE`/`SQL_DATA_TYPE` `4` (`int`),
`TYPE_NAME` `int`, `COLUMN_SIZE` `10`, `BUFFER_LENGTH` `4`, `NULLABLE` `0`,
`ORDINAL_POSITION` `0`, `IS_NULLABLE` `NO`.

## Replay plan

- **`DriverApi` surface.** Add a
  `procedure_columns(statement, catalog, schema, proc, column)` method named
  after the entrypoint (`SQLProcedureColumns` → `procedure_columns`), with each
  filter represented by the existing `FilterArg` decoding so a null pointer, a
  NUL-terminated buffer, and an explicit length can be passed.
- **Call decoding.** The handle is `"stmt"`/`"null"`; a null handle goes to the
  driver and returns `SQL_INVALID_HANDLE`. The four filters decode from
  `catalog`/`schema`/`proc`/`column` (with the recorded `*Text`/`*Length`). No
  result summary is needed: the fixture matches only `return`/`sql_state`; the
  recorded `result` is reference-only. Later metadata/fetch steps read the
  cursor through the existing methods.
- **Registry.** `"SQLProcedureColumns"` is in `KNOWN_CALLS` and
  `SUPPORTED_CALLS` in `test-harness/src/function_baseline_replay.rs` with its
  `execute_step` arm, so the appended scenario replays through the existing
  mapping.
- **`PENDING_REPLAY`.** No explicit entries are added. The 22 flex/portable
  scenarios replay green now that the `SQLProcedureColumns` replay mapping has
  landed; the three `dm` scenarios never replay. The harness tests stay green.
- **Golden list.** The 22 scenarios are listed in
  `replayable_scenarios_are_the_expected_set` in
  `test-harness/src/function_baseline_replay.rs`; the appended
  `sql_procedure_columns_catalog_empty` scenario was added to that list in this
  capture commit and replays green against the mock.
- **Assertions.** `step_matches`; `match` is `["return"]` for every successful
  call and `["return", "sql_state"]` for the `HY090`, `24000`, and `HY010`
  errors and for the `SQL_INVALID_HANDLE` after-disconnect step. No `result`
  field is matched.
- **Value policy.** The fixture never pins a row value, procedure identifier,
  `COLUMN_TYPE` code, `DATA_TYPE`/`TYPE_NAME`/size value, or total row count.
  The mock and CSV samples expose their own procedure catalog and pin their
  rows in their own test layers.

Per-scenario replay outcome:

| Scenario | Now | After `SQLProcedureColumns` lands |
|---|---|---|
| `sql_procedure_columns_all` | pending (no mapping) | green |
| `sql_procedure_columns_catalog` | pending | green |
| `sql_procedure_columns_catalog_empty` | green (fixture appended after the mapping landed; successful empty result, rows never matched) | green |
| `sql_procedure_columns_catalog_no_match` | pending | green (successful empty result) |
| `sql_procedure_columns_catalog_percent_literal` | pending | green (successful empty result) |
| `sql_procedure_columns_schema` | pending | green |
| `sql_procedure_columns_schema_pattern_percent` | pending | green |
| `sql_procedure_columns_schema_no_match` | pending | green (successful empty result) |
| `sql_procedure_columns_proc` | pending | green |
| `sql_procedure_columns_proc_pattern_percent` | pending | green |
| `sql_procedure_columns_proc_pattern_underscore` | pending | green |
| `sql_procedure_columns_proc_no_match` | pending | green (successful empty result) |
| `sql_procedure_columns_column` | pending | green |
| `sql_procedure_columns_column_pattern_percent` | pending | green |
| `sql_procedure_columns_column_pattern_underscore` | pending | green |
| `sql_procedure_columns_column_no_match` | pending | green (successful empty result) |
| `sql_procedure_columns_null_vs_empty` | pending | green (unfiltered list, then empty) |
| `sql_procedure_columns_open_cursor` | pending | green (`SQL_ERROR`/`24000`) |
| `sql_procedure_columns_after_prepare` | pending | green (`SQLExecute` `HY010`) |
| `sql_procedure_columns_then_metadata` | pending | green (metadata reads the catalog IRD) |
| `sql_procedure_columns_then_fetch` | pending | green (fetch/get-data read the catalog page) |
| `sql_procedure_columns_after_disconnect` | pending | green (`SQL_INVALID_HANDLE`) |
| `sql_procedure_columns_negative_length` | never replays (dm) | never replays; host-only test pins `HY090` |
| `sql_procedure_columns_stale_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |
| `sql_procedure_columns_null_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |

## Conflicts / pending

- **No reference/capture conflict.** The literal `CatalogName` (`fl%` returns
  nothing), the `%`/`_` `SchemaName`/`ProcName`/`ColumnName` patterns, the
  all-null unfiltered list, the `HY090` negative length, the open-cursor
  `24000`, and the prepared-state clearing all agree between the reference and
  the capture.
- **SQL Server returns 20 columns.** Columns 1–19 are the reference columns in
  order; SQL Server adds `SS_DATA_TYPE` as a driver-defined column 20. The
  reference explicitly permits "additional columns beyond column 19", so this
  is a permitted driver choice, not a conflict. The `then_metadata` scenario
  describes the 19 reference columns.
- **SQL Server returns only the return-value row.** For the two parameterless
  baseline procedures, SQL Server returns one `@RETURN_VALUE` row each
  (`COLUMN_TYPE` 5, `SQL_RETURN_VALUE`) and no result-set columns. The
  reference permits a driver to return only parameter information and not
  result-set columns. The row values are reference-only and never matched.
- **SQL Server returns wide character columns.** `PROCEDURE_CAT`,
  `PROCEDURE_SCHEM`, `PROCEDURE_NAME`, `COLUMN_NAME`, `TYPE_NAME`, and
  `COLUMN_DEF` are `SQL_WVARCHAR` where the reference says `Varchar`. This is a
  permitted driver-defined metadata choice, not a capture/reference conflict.
- **`HY090` is DM-produced but the tool records `origin` as `driver`.** The
  message is `[Microsoft][ODBC Driver Manager] ...` and the reference annotates
  it (DM); the origin heuristic labels any diagnostic attached to a valid
  statement handle as `driver`. The scenario is classified `portability = "dm"`
  (the `SQLPrimaryKeys`/`SQLForeignKeys`/`SQLStatistics`/`SQLProcedures`
  precedent), so the recorded `origin` label does not change replay policy.
- **No new data fixture.** The two existing parameterless procedures suffice
  for the shape, type, and `IS_NULLABLE` columns and the `SQL_RETURN_VALUE`
  code. A parameterized probe would change the `sql_procedures_*` reference-only
  total row counts for behavior no scenario matches, so none is added.
- **Baseline fixture change.** `ProcedureColumnsScenarios.cs`,
  `ScenarioContext.GetProcedureColumns`/`ProcedureColumnsResult`, the
  `SQLProcedureColumns` P/Invoke, and `Catalog.All` add the 25 scenarios (24
  from the original fixture commit plus the appended empty-catalog capture).
  The checked-in JSON diff is insertion-only; no existing scenario changed.
- **Pending replay dependency.** None: the host entrypoint, replay mapping,
  mock, and sample backends have landed, and `sql_procedure_columns_catalog_empty`
  replays green. Aligning the mock and the three sample backends so that an
  empty `CatalogName` selects a NULL-catalog row is part of the implementation
  commit of this PR. No explicit `PENDING_REPLAY` entry is added for it.
