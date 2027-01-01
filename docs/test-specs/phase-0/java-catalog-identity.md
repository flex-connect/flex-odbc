# Java sample catalog identity and filters (Phase 0, task `java-catalog-identity`)

The Java sample's `TableCatalog`, `ColumnCatalog`, `PrimaryKeyCatalog`, and
`ForeignKeyCatalog` declare no catalog or schema and reject every non-null
catalog/schema filter, so catalog calls filtered by `flex_odbc_test`/`dbo`
return empty result sets. This fixture changes those four catalogs to report
`flex_odbc_test` and `dbo`, honor the reference's filter and pattern semantics
per function, and makes the H2 in-memory database resolve the three-part name
`"flex_odbc_test"."dbo"."customers"`.

The Phase 5 closeout task `sql-attr-metadata-id-async-adr-closeout`
(`DEF-2026-12-23-java-catalog-identity-statistics-privileges`) extends this
fixture to the four remaining sample catalogs, `StatisticsCatalog`,
`SpecialColumnsCatalog`, `TablePrivilegesCatalog`, and
`ColumnPrivilegesCatalog`. Under `SQL_ATTR_METADATA_ID = SQL_TRUE` their
catalog filter matches `flex_odbc_test` and their schema filter matches `dbo`
through `TableCatalog.identifierMatches`; their row values stay exactly as the
mock sidecar reports them. `SQL_FALSE` keeps the catalog-less sample behavior.
`SQLProcedures` and `SQLProcedureColumns` remain out of scope and keep today's
rows and tests.

This is Power BI gap 2 of 3. It is sample-only: no ODBC entrypoint, SQLSTATE
surface, wire message, host, proto, or baseline changes. No ODBC reference
capture is used and `test-data/expected/*` is untouched. The normative source
for behavior is the eight reference pages below plus the repo's
`.claude/rules/odbc-behavior.md` entries for `SQLTables`, `SQLColumns`,
`SQLPrimaryKeys`, the literal-value catalog functions, and
`SQL_ATTR_METADATA_ID`.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqltables-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolumns-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprimarykeys-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlforeignkeys-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlstatistics-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlspecialcolumns-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqltableprivileges-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolumnprivileges-function?view=sql-server-ver17
- `.claude/rules/odbc-behavior.md`: the `SQLTables`, `SQLColumns`, and
  `SQLPrimaryKeys` bullets, the `SQLForeignKeys`/other catalog bullet, and the
  `SQLSetStmtAttr` `SQL_ATTR_METADATA_ID` note.
- ADR 0015 §2 (catalog-owned metadata, the `dbo` H2 schema) and §7
  (three-part names note, reconciled in "Conflicts resolved").
- Task goal `java-catalog-identity` in the queue record: report
  `TABLE_CAT = flex_odbc_test` and `TABLE_SCHEM = dbo`, honor the exact and
  wildcard filters, keep null-filter behavior, and resolve the three-part name.
- Phase 5 closeout task `sql-attr-metadata-id-async-adr-closeout` in the queue
  record: close `DEF-2026-12-23-java-catalog-identity-statistics-privileges`
  by reconciling the four remaining catalog models with the mock sidecar under
  `SQL_TRUE`, without changing their reported rows or `SQL_FALSE` behavior.

## Reference digest

Verbatim from the pages above (fetched once per page). The original four pages
were fetched for the phase-0 fixture; the four catalog pages used by the Phase 5
closeout reconciliation were fetched once during that task. The pages are the
ODBC 3.x SQL Server view; the rules the fixture relies on are the same in the
generic ODBC reference. The full verbatim SQLSTATE tables for the four catalog
pages are also reused in `docs/test-specs/phase-5/sql-statistics.md`,
`sql-special-columns.md`, `sql-table-privileges.md`, and
`sql-column-privileges.md` §Reference digest.

### SQLTables

**Returns**

```text
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.
```

**Diagnostics**

When **SQLTables** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an associated
SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType*
of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The following table
lists the SQLSTATE values typically returned by **SQLTables** and explains each
one in the context of this function; the notation "(DM)" precedes the
descriptions of SQLSTATEs returned by the Driver Manager. The return code
associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL_NO_DATA and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL_NO_DATA. A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back because of a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, the *CatalogName* argument was a null pointer, and the SQL_CATALOG_NAME *InfoType* returns that catalog names are supported. (DM) The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, and the *SchemaName* or *TableName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when SQLTables was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the length arguments was less than 0 but not equal to SQL_NTS. The value of one of the name length arguments exceeded the maximum length value for the corresponding name. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A catalog was specified, and the driver or data source does not support catalogs. A schema was specified, and the driver or data source does not support schemas. A string search pattern was specified for the catalog name, table schema, or table name, and the data source does not support search patterns for one or more of those arguments. The combination of the current settings of the SQL_ATTR_CONCURRENCY and SQL_ATTR_CURSOR_TYPE statement attributes was not supported by the driver or data source. The SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_VARIABLE, and the SQL_ATTR_CURSOR_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the requested result set. The timeout period is set through **SQLSetStmtAttr**, SQL_ATTR_QUERY_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

**Arguments (verbatim)**

*CatalogName* [Input] Catalog name. The *CatalogName* argument accepts search
patterns if the SQL_ODBC_VERSION environment attribute is SQL_OV_ODBC3; it does
not accept search patterns if SQL_OV_ODBC2 is set. If a driver supports catalogs
for some tables but not for others, such as when a driver retrieves data from
different DBMSs, an empty string ("") indicates those tables that do not have
catalogs.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*CatalogName* is treated as an identifier and its case is not significant. If it
is SQL_FALSE, *CatalogName* is a pattern value argument; it is treated
literally, and its case is significant.

*SchemaName* [Input] String search pattern for schema names. If a driver
supports schemas for some tables but not for others, such as when the driver
retrieves data from different DBMSs, an empty string ("") indicates those tables
that do not have schemas.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*SchemaName* is treated as an identifier and its case is not significant. If it
is SQL_FALSE, *SchemaName* is a pattern value argument; it is treated literally,
and its case is significant.

*TableName* [Input] String search pattern for table names.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*TableName* is treated as an identifier and its case is not significant. If it
is SQL_FALSE, *TableName* is a pattern value argument; it is treated literally,
and its case is significant.

*TableType* [Input] List of table types to match.

Notice that the SQL_ATTR_METADATA_ID statement attribute has no effect upon the
*TableType* argument. *TableType* is a value list argument, regardless of the
setting of SQL_ATTR_METADATA_ID.

**Comments (verbatim, the applicable rules)**

The *SchemaName* and *TableName* arguments accept search patterns. The
*CatalogName* argument accepts search patterns if the SQL_ODBC_VERSION
environment attribute is SQL_OV_ODBC3; it does not accept search patterns if
SQL_OV_ODBC2 is set. If SQL_OV_ODBC3 is set, an ODBC 3*.x* driver will require
that wildcard characters in the *CatalogName* argument be escaped to be treated
literally.

If *TableType* is not an empty string, it must contain a list of comma-separated
values for the types of interest; each value can be enclosed in single quotation
marks (') or unquoted, for example, 'TABLE', 'VIEW' or TABLE, VIEW. An
application should always specify the table type in uppercase; the driver should
convert the table type to whatever case is needed by the data source. If the
data source does not support a specified table type, **SQLTables** does not
return any results for that type.

**SQLTables** returns the results as a standard result set, ordered by
TABLE_TYPE, TABLE_CAT, TABLE_SCHEM, and TABLE_NAME.

**Result columns (verbatim)**

| Column name | Column number | Data type | Comments |
| --- | --- | --- | --- |
| TABLE_CAT (ODBC 1.0) | 1 | Varchar | Catalog name; NULL if not applicable to the data source. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have catalogs. |
| TABLE_SCHEM (ODBC 1.0) | 2 | Varchar | Schema name; NULL if not applicable to the data source. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have schemas. |
| TABLE_NAME (ODBC 1.0) | 3 | Varchar | Table name. |
| TABLE_TYPE (ODBC 1.0) | 4 | Varchar | Table type name; one of the following: "TABLE", "VIEW", "SYSTEM TABLE", "GLOBAL TEMPORARY", "LOCAL TEMPORARY", "ALIAS", "SYNONYM", or a data source-specific type name. The meanings of "ALIAS" and "SYNONYM" are driver-specific. |
| REMARKS (ODBC 1.0) | 5 | Varchar | A description of the table. |

### SQLColumns

**Returns**

```text
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.
```

**Diagnostics**

When **SQLColumns** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an associated
SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType*
of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The following table
lists the SQLSTATE values typically returned by **SQLColumns** and explains
each one in the context of this function; the notation "(DM)" precedes the
descriptions of SQLSTATEs returned by the Driver Manager. The return code
associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL_NO_DATA, and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL_NO_DATA. A cursor was open on the *StatementHandle* but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back because of a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, the *CatalogName* argument was a null pointer, and the SQL_CATALOG_NAME *InfoType* returns that catalog names are supported. (DM) The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, and the *SchemaName*, *TableName*, or *ColumnName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLColumns** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the name length arguments was less than 0 but not equal to SQL_NTS. |
|  |  | The value of one of the name length arguments exceeded the maximum length value for the corresponding catalog or name. The maximum length of each catalog or name can be obtained by calling **SQLGetInfo** with the *InfoType* values. (See "Comments.") |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A catalog name was specified, and the driver or data source does not support catalogs. A schema name was specified, and the driver or data source does not support schemas. A string search pattern was specified for the schema name, table name, or column name, and the data source does not support search patterns for one or more of those arguments. The combination of the current settings of the SQL_ATTR_CONCURRENCY and SQL_ATTR_CURSOR_TYPE statement attributes was not supported by the driver or data source. The SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_VARIABLE, and the SQL_ATTR_CURSOR_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL_ATTR_QUERY_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

**Arguments (verbatim, applicable rules)**

*CatalogName* [Input] Catalog name. If a driver supports catalogs for some
tables but not for others, such as when the driver retrieves data from different
DBMSs, an empty string ("") indicates those tables that do not have catalogs.
*CatalogName* cannot contain a string search pattern.

Note: If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*CatalogName* is treated as an identifier and its case is not significant. If it
is SQL_FALSE, *CatalogName* is an ordinary argument; it is treated literally,
and its case is significant.

*SchemaName* [Input] String search pattern for schema names. If a driver
supports schemas for some tables but not for others, such as when the driver
retrieves data from different DBMSs, an empty string ("") indicates those tables
that do not have schemas.

Note: If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*SchemaName* is treated as an identifier and its case is not significant. If it
is SQL_FALSE, *SchemaName* is a pattern value argument; it is treated literally,
and its case is significant.

*TableName* [Input] String search pattern for table names.

Note: If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*TableName* is treated as an identifier and its case is not significant. If it
is SQL_FALSE, *TableName* is a pattern value argument; it is treated literally,
and its case is significant.

*ColumnName* [Input] String search pattern for column names.

Note: If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*ColumnName* is treated as an identifier and its case is not significant. If it
is SQL_FALSE, *ColumnName* is a pattern value argument; it is treated literally,
and its case is significant.

**Comments (verbatim, applicable rules)**

**SQLColumns** returns the results as a standard result set, ordered by
TABLE_CAT, TABLE_SCHEM, TABLE_NAME, and ORDINAL_POSITION.

**Result columns (verbatim)**

| Column name | Column number | Data type | Comments |
| --- | --- | --- | --- |
| TABLE_CAT (ODBC 1.0) | 1 | Varchar | Catalog name; NULL if not applicable to the data source. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have catalogs. |
| TABLE_SCHEM (ODBC 1.0) | 2 | Varchar | Schema name; NULL if not applicable to the data source. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have schemas. |
| TABLE_NAME (ODBC 1.0) | 3 | Varchar not NULL | Table name. |
| COLUMN_NAME (ODBC 1.0) | 4 | Varchar not NULL | Column name. The driver returns an empty string for a column that does not have a name. |
| DATA_TYPE (ODBC 1.0) | 5 | Smallint not NULL | SQL data type. This can be an ODBC SQL data type or a driver-specific SQL data type. For datetime and interval data types, this column returns the concise data type (such as SQL_TYPE_DATE or SQL_INTERVAL_YEAR_TO_MONTH, instead of the nonconcise data type such as SQL_DATETIME or SQL_INTERVAL). For a list of valid ODBC SQL data types, see [SQL Data Types](../appendixes/sql-data-types) in Appendix D: Data Types. For information about driver-specific SQL data types, see the driver's documentation. The data types returned for ODBC 3.*x* and ODBC 2.*x* applications may be different. For more information, see [Backward Compatibility and Standards Compliance](../develop-app/backward-compatibility-and-standards-compliance). |
| TYPE_NAME (ODBC 1.0) | 6 | Varchar not NULL | Data source-dependent data type name; for example, "CHAR", "VARCHAR", "MONEY", "LONG VARBINAR", or "CHAR ( ) FOR BIT DATA". |
| COLUMN_SIZE (ODBC 1.0) | 7 | Integer | If DATA_TYPE is SQL_CHAR or SQL_VARCHAR, this column contains the maximum length in characters of the column. For datetime data types, this is the total number of characters required to display the value when it is converted to characters. For numeric data types, this is either the total number of digits or the total number of bits allowed in the column, according to the NUM_PREC_RADIX column. For interval data types, this is the number of characters in the character representation of the interval literal (as defined by the interval leading precision, see [Interval Data Type Length](../appendixes/interval-data-type-length) in Appendix D: Data Types). For more information, see [Column Size, Decimal Digits, Transfer Octet Length, and Display Size](../appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size) in Appendix D: Data Types. |
| BUFFER_LENGTH (ODBC 1.0) | 8 | Integer | The length in bytes of data transferred on an SQLGetData, SQLFetch, or SQLFetchScroll operation if SQL_C_DEFAULT is specified. For numeric data, this size may differ from the size of the data stored on the data source. This value might differ from COLUMN_SIZE column for character data. For more information about length, see [Column Size, Decimal Digits, Transfer Octet Length, and Display Size](../appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size) in Appendix D: Data Types. |
| DECIMAL_DIGITS (ODBC 1.0) | 9 | Smallint | The total number of significant digits to the right of the decimal point. For SQL_TYPE_TIME and SQL_TYPE_TIMESTAMP, this column contains the number of digits in the fractional seconds component. For the other data types, this is the decimal digits of the column on the data source. For interval data types that contain a time component, this column contains the number of digits to the right of the decimal point (fractional seconds). For interval data types that do not contain a time component, this column is 0. For more information about decimal digits, see [Column Size, Decimal Digits, Transfer Octet Length, and Display Size](../appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size) in Appendix D: Data Types. NULL is returned for data types where DECIMAL_DIGITS is not applicable. |
| NUM_PREC_RADIX (ODBC 1.0) | 10 | Smallint | For numeric data types, either 10 or 2. If it is 10, the values in COLUMN_SIZE and DECIMAL_DIGITS give the number of decimal digits allowed for the column. For example, a DECIMAL(12,5) column would return a NUM_PREC_RADIX of 10, a COLUMN_SIZE of 12, and a DECIMAL_DIGITS of 5; a FLOAT column could return a NUM_PREC_RADIX of 10, a COLUMN_SIZE of 15, and a DECIMAL_DIGITS of NULL. If it is 2, the values in COLUMN_SIZE and DECIMAL_DIGITS give the number of bits allowed in the column. For example, a FLOAT column could return a RADIX of 2, a COLUMN_SIZE of 53, and a DECIMAL_DIGITS of NULL. NULL is returned for data types where NUM_PREC_RADIX is not applicable. |
| NULLABLE (ODBC 1.0) | 11 | Smallint not NULL | SQL_NO_NULLS if the column could not include NULL values. SQL_NULLABLE if the column accepts NULL values. SQL_NULLABLE_UNKNOWN if it is not known whether the column accepts NULL values. The value returned for this column differs from the value returned for the IS_NULLABLE column. The NULLABLE column indicates with certainty that a column can accept NULLs, but cannot indicate with certainty that a column does not accept NULLs. The IS_NULLABLE column indicates with certainty that a column cannot accept NULLs, but cannot indicate with certainty that a column accepts NULLs. |
| REMARKS (ODBC 1.0) | 12 | Varchar | A description of the column. |
| COLUMN_DEF (ODBC 3.0) | 13 | Varchar | The default value of the column. The value in this column should be interpreted as a string if it is enclosed in quotation marks. If NULL was specified as the default value, this column is the word NULL, not enclosed in quotation marks. If the default value cannot be represented without truncation, this column contains TRUNCATED, without enclosing single quotation marks. If no default value was specified, this column is NULL. The value of COLUMN_DEF can be used in generating a new column definition, except when it contains the value TRUNCATED. |
| SQL_DATA_TYPE (ODBC 3.0) | 14 | Smallint not NULL | SQL data type, as it appears in the SQL_DESC_TYPE record field in the IRD. This can be an ODBC SQL data type or a driver-specific SQL data type. This column is the same as the DATA_TYPE column, except for datetime and interval data types. This column returns the nonconcise data type (such as SQL_DATETIME or SQL_INTERVAL), instead of the concise data type (such as SQL_TYPE_DATE or SQL_INTERVAL_YEAR_TO_MONTH) for datetime and interval data types. If this column returns SQL_DATETIME or SQL_INTERVAL, the specific data type can be determined from the SQL_DATETIME_SUB column. For a list of valid ODBC SQL data types, see [SQL Data Types](../appendixes/sql-data-types) in Appendix D: Data Types. For information about driver-specific SQL data types, see the driver's documentation. The data types returned for ODBC 3.*x* and ODBC 2.*x* applications may be different. For more information, see [Backward Compatibility and Standards Compliance](../develop-app/backward-compatibility-and-standards-compliance). |
| SQL_DATETIME_SUB (ODBC 3.0) | 15 | Smallint | The subtype code for datetime and interval data types. For other data types, this column returns a NULL. For more information about datetime and interval subcodes, see "SQL_DESC_DATETIME_INTERVAL_CODE" in [SQLSetDescField](sqlsetdescfield-function). |
| CHAR_OCTET_LENGTH (ODBC 3.0) | 16 | Integer | The maximum length in bytes of a character or binary data type column. For all other data types, this column returns a NULL. |
| ORDINAL_POSITION (ODBC 3.0) | 17 | Integer not NULL | The ordinal position of the column in the table. The first column in the table is number 1. |
| IS_NULLABLE (ODBC 3.0) | 18 | Varchar | "NO" if the column does not include NULLs. "YES" if the column could include NULLs. This column returns a zero-length string if nullability is unknown. ISO rules are followed to determine nullability. An ISO SQL-compliant DBMS cannot return an empty string. The value returned for this column differs from the value returned for the NULLABLE column. (See the description of the NULLABLE column.) |

### SQLPrimaryKeys

**Returns**

```text
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.
```

**Diagnostics**

When **SQLPrimaryKeys** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLPrimaryKeys** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | (DM) A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called. A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | (DM) The *TableName* argument was a null pointer. The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, the *CatalogName* argument was a null pointer, and **SQLGetInfo** with the SQL_CATALOG_NAME information type returns that catalog names are supported. (DM) The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, and the *SchemaName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLPrimaryKeys** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the name length arguments was less than 0 but not equal to SQL_NTS, and the associated name argument is not a null pointer. The value of one of the name length arguments exceeded the maximum length value for the corresponding name. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A catalog was specified, and the driver or data source does not support catalogs. A schema was specified and the driver or data source does not support schemas. The combination of the current settings of the SQL_ATTR_CONCURRENCY and SQL_ATTR_CURSOR_TYPE statement attributes was not supported by the driver or data source. The SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_VARIABLE, and the SQL_ATTR_CURSOR_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The timeout period expired before the data source returned the requested result set. The timeout period is set through **SQLSetStmtAttr**, SQL_ATTR_QUERY_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

**Arguments (verbatim)**

*CatalogName* [Input] Catalog name. If a driver supports catalogs for some
tables but not for others, such as when the driver retrieves data from different
DBMSs, an empty string ("") denotes those tables that do not have catalogs.
*CatalogName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*CatalogName* is treated as an identifier and its case is not significant. If it
is SQL_FALSE, *CatalogName* is an ordinary argument; it is treated literally,
and its case is significant.

*SchemaName* [Input] Schema name. If a driver supports schemas for some tables
but not for others, such as when the driver retrieves data from different
DBMSs, an empty string ("") denotes those tables that do not have schemas.
*SchemaName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*SchemaName* is treated as an identifier and its case is not significant. If it
is SQL_FALSE, *SchemaName* is an ordinary argument; it is treated literally, and
its case is not significant.

*TableName* [Input] Table name. This argument cannot be a null pointer.
*TableName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*TableName* is treated as an identifier and its case is not significant. If it
is SQL_FALSE, *TableName* is an ordinary argument; it is treated literally, and
its case is not significant.

**Comments (verbatim, applicable rules)**

**SQLPrimaryKeys** returns the results as a standard result set, ordered by
TABLE_CAT, TABLE_SCHEM, TABLE_NAME, and KEY_SEQ.

**Result columns (verbatim)**

| Column name | Column number | Data type | Comments |
| --- | --- | --- | --- |
| TABLE_CAT (ODBC 1.0) | 1 | Varchar | Primary key table catalog name; NULL if not applicable to the data source. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have catalogs. |
| TABLE_SCHEM (ODBC 1.0) | 2 | Varchar | Primary key table schema name; NULL if not applicable to the data source. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have schemas. |
| TABLE_NAME (ODBC 1.0) | 3 | Varchar not NULL | Primary key table name. |
| COLUMN_NAME (ODBC 1.0) | 4 | Varchar not NULL | Primary key column name. The driver returns an empty string for a column that does not have a name. |
| KEY_SEQ (ODBC 1.0) | 5 | Smallint not NULL | Column sequence number in key (starting with 1). |
| PK_NAME (ODBC 2.0) | 6 | Varchar | Primary key name. NULL if not applicable to the data source. |

### SQLForeignKeys

**Returns**

```text
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.
```

**Diagnostics**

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
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*, and then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | (DM) The arguments *PKTableName* and *FKTableName* were both null pointers. The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, the *FKCatalogName* or *PKCatalogName* argument was a null pointer, and the SQL_CATALOG_NAME *InfoType* returns that catalog names are supported. (DM) The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, and the *FKSchemaName*, *PKSchemaName*, *FKTableName*, or *PKTableName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the SQLForeignKeys function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the name length arguments was less than 0 but not equal to SQL_NTS. |
|  |  | The value of one of the name length arguments exceeded the maximum length value for the corresponding name. (See "Comments.") |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A catalog name was specified, and the driver or data source does not support catalogs. A schema name was specified, and the driver or data source does not support schemas. |
|  |  | The combination of the current settings of the SQL_ATTR_CONCURRENCY and SQL_ATTR_CURSOR_TYPE statement attributes was not supported by the driver or data source. The SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_VARIABLE, and the SQL_ATTR_CURSOR_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL_ATTR_QUERY_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

**Arguments (verbatim, applicable rules)**

*PKCatalogName* [Input] Primary key table catalog name. If a driver supports
catalogs for some tables but not for others, such as when the driver retrieves
data from different DBMSs, an empty string ("") denotes those tables that do not
have catalogs. *PKCatalogName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*PKCatalogName* is treated as an identifier and its case is not significant. If
it is SQL_FALSE, *PKCatalogName* is an ordinary argument; it is treated
literally, and its case is significant.

*PKSchemaName* [Input] Primary key table schema name. If a driver supports
schemas for some tables but not for others, such as when the driver retrieves
data from different DBMSs, an empty string ("") denotes those tables that do not
have schemas. *PKSchemaName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*PKSchemaName* is treated as an identifier and its case is not significant. If
it is SQL_FALSE, *PKSchemaName* is an ordinary argument; it is treated
literally, and its case is significant.

*PKTableName* [Input] Primary key table name. *PKTableName* cannot contain a
string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*PKTableName* is treated as an identifier and its case is not significant. If it
is SQL_FALSE, *PKTableName* is an ordinary argument; it is treated literally,
and its case is significant.

*FKCatalogName* [Input] Foreign key table catalog name. If a driver supports
catalogs for some tables but not for others, such as when the driver retrieves
data from different DBMSs, an empty string ("") denotes those tables that do not
have catalogs. *FKCatalogName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*FKCatalogName* is treated as an identifier and its case is not significant. If
it is SQL_FALSE, *FKCatalogName* is an ordinary argument; it is treated
literally, and its case is significant.

*FKSchemaName* [Input] Foreign key table schema name. If a driver supports
schemas for some tables but not for others, such as when the driver retrieves
data from different DBMSs, an empty string ("") denotes those tables that do not
have schemas. *FKSchemaName* cannot contain a string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*FKSchemaName* is treated as an identifier and its case is not significant. If
it is SQL_FALSE, *FKSchemaName* is an ordinary argument; it is treated
literally, and its case is significant.

*FKTableName* [Input] Foreign key table name. *FKTableName* cannot contain a
string search pattern.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*FKTableName* is treated as an identifier and its case is not significant. If it
is SQL_FALSE, *FKTableName* is an ordinary argument; it is treated literally,
and its case is significant.

**Comments (verbatim, applicable rules)**

If **PKTableName* contains a table name, **SQLForeignKeys** returns a result
set that contains the primary key of the specified table and all the foreign
keys that refer to it. The list of foreign keys in other tables does not include
foreign keys that point to unique constraints in the specified table.

If **FKTableName* contains a table name, **SQLForeignKeys** returns a result
set that contains all the foreign keys in the specified table that point to
primary keys in other tables, and the primary keys in the other tables to which
they refer. The list of foreign keys in the specified table does not contain
foreign keys that refer to unique constraints in other tables.

If both **PKTableName* and **FKTableName* contain table names,
**SQLForeignKeys** returns the foreign keys in the table specified in
**FKTableName* that refer to the primary key of the table specified in
**PKTableName*. This should be one key at most.

**SQLForeignKeys** returns results as a standard result set. If the foreign keys
associated with a primary key are requested, the result set is ordered by
FKTABLE_CAT, FKTABLE_SCHEM, FKTABLE_NAME, and KEY_SEQ. If the primary keys
associated with a foreign key are requested, the result set is ordered by
PKTABLE_CAT, PKTABLE_SCHEM, PKTABLE_NAME, and KEY_SEQ.

**Result columns (verbatim)**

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

### SQLStatistics

From the `SQLStatistics` page (fetched once for this task).

#### Returns

> `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_STILL_EXECUTING`, `SQL_ERROR`, or `SQL_INVALID_HANDLE`.

#### SQLSTATE (applicable rows)

`HY009` — Invalid use of null pointer:

> The *TableName* argument was a null pointer. The `SQL_ATTR_METADATA_ID` statement attribute was set to `SQL_TRUE`, the *CatalogName* argument was a null pointer, and the `SQL_CATALOG_NAME` *InfoType* returns that catalog names are supported. (DM) The `SQL_ATTR_METADATA_ID` statement attribute was set to `SQL_TRUE`, and the *SchemaName* argument was a null pointer.

The page also lists `01000`, `08S01`, `24000`, `40001`, `40003`, `HY000`, `HY001`, `HY008`, `HY010`, `HY013`, `HY090`, `HY100`, `HY101`, `HY117`, `HYC00`, `HYT00`, `HYT01`, `IM001`, `IM017`, and `IM018`; the full rows are in the phase-5 digest.

#### Applicable argument rules

> If the `SQL_ATTR_METADATA_ID` statement attribute is set to `SQL_TRUE`, *CatalogName* is treated as an identifier and its case isn't significant. If it's `SQL_FALSE`, *CatalogName* is an ordinary argument; it's treated literally, and its case is significant.

The same `SQL_TRUE` identifier / `SQL_FALSE` ordinary-argument rule applies to *SchemaName* and *TableName*. *CatalogName* and *SchemaName* can't contain a string search pattern; *TableName* "can't be a null pointer" and can't contain a string search pattern. *Unique* is `SQL_INDEX_UNIQUE` or `SQL_INDEX_ALL`; *Reserved* is `SQL_QUICK` or `SQL_ENSURE` and affects `CARDINALITY`/`PAGES` only.

> `SQLStatistics` returns information about a single table as a standard result set, ordered by `NON_UNIQUE`, `TYPE`, `INDEX_QUALIFIER`, `INDEX_NAME`, and `ORDINAL_POSITION`.

If the row corresponds to a table, `TYPE` is `SQL_TABLE_STAT` and `NON_UNIQUE`, `INDEX_QUALIFIER`, `INDEX_NAME`, `ORDINAL_POSITION`, `COLUMN_NAME`, and `ASC_OR_DESC` are `NULL`.

### SQLSpecialColumns

From the `SQLSpecialColumns` page (fetched once for this task).

#### Returns

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE (applicable rows)

`HY009` — Invalid use of null pointer:

> The *TableName* argument was a null pointer. The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, the *CatalogName* argument was a null pointer, and the SQL_CATALOG_NAME *InfoType* returns that catalog names are supported. (DM) The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, and the *SchemaName* argument was a null pointer.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| HY097 | Column type out of range | (DM) An invalid *IdentifierType* value was specified. |
| HY098 | Scope type out of range | (DM) An invalid *Scope* value was specified. |
| HY099 | Nullable type out of range | (DM) An invalid *Nullable* value was specified. |

The page also lists the shared catalog SQLSTATEs whose full rows are in the phase-5 digest.

#### Applicable argument rules

> If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE, *CatalogName* is treated as an identifier and its case is not significant. If it is SQL_FALSE, *CatalogName* is an ordinary argument; it is treated literally, and its case is significant.

The same rule applies to *SchemaName* and *TableName*; *TableName* "cannot be a null pointer". *IdentifierType* is `SQL_BEST_ROWID` or `SQL_ROWVER`; *Scope* is `SQL_SCOPE_CURROW`, `SQL_SCOPE_TRANSACTION`, or `SQL_SCOPE_SESSION`; *Nullable* is `SQL_NO_NULLS` or `SQL_NULLABLE`.

> If the *IdentifierType*, *Scope*, or *Nullable* arguments specify characteristics that are not supported by the data source, **SQLSpecialColumns** returns an empty result set.

> **SQLSpecialColumns** returns the results as a standard result set, ordered by SCOPE.

### SQLTablePrivileges

From the `SQLTablePrivileges` page (fetched once for this task).

#### Returns

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE (applicable rows)

`HY009` — Invalid use of null pointer:

> The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, the *CatalogName* argument was a null pointer, and the SQL_CATALOG_NAME *InfoType* returns that catalog names are supported. (DM) The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, and the *SchemaName* or *TableName* argument was a null pointer.

The page also lists the shared catalog SQLSTATEs whose full rows are in the phase-5 digest.

#### Applicable argument rules

> If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE, *CatalogName* is treated as an identifier and its case is not significant. If it is SQL_FALSE, *CatalogName* is an ordinary argument; it is treated literally, and its case is significant.

*SchemaName* and *TableName* are string search patterns when the attribute is `SQL_FALSE`; when it is `SQL_TRUE`, each is "treated as an identifier and its case is not significant". *CatalogName* "cannot contain a string search pattern".

> **SQLTablePrivileges** returns the results as a standard result set, ordered by TABLE_CAT, TABLE_SCHEM, TABLE_NAME, PRIVILEGE, and GRANTEE.

### SQLColumnPrivileges

From the `SQLColumnPrivileges` page (fetched once for this task).

#### Returns

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE (applicable rows)

`HY009` — Invalid use of null pointer:

> The *TableName* argument was a null pointer. The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, the *CatalogName* argument was a null pointer, and the SQL_CATALOG_NAME *InfoType* returns that catalog names are supported. (DM) The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, and the *SchemaName* or *ColumnName* argument was a null pointer.

The page also lists the shared catalog SQLSTATEs whose full rows are in the phase-5 digest.

#### Applicable argument rules

> If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE, *CatalogName* is treated as an identifier and its case is not significant. If it is SQL_FALSE, *CatalogName* is an ordinary argument; it is treated literally, and its case is significant.

*SchemaName* and *TableName* follow the same `SQL_TRUE` identifier / `SQL_FALSE` ordinary-argument rule; *TableName* "cannot be a null pointer". *ColumnName* is a string search pattern under `SQL_FALSE` and "treated as an identifier and its case is not significant" under `SQL_TRUE`.

> **SQLColumnPrivileges** returns the results as a standard result set, ordered by TABLE_CAT, TABLE_SCHEM, TABLE_NAME, COLUMN_NAME, and PRIVILEGE.

## Scope decision

The four original catalog models (`TableCatalog`, `ColumnCatalog`,
`PrimaryKeyCatalog`, `ForeignKeyCatalog`) report the identity and keep their
existing filter rules. The Phase 5 closeout extends scope to the four remaining
sample catalog models (`StatisticsCatalog`, `SpecialColumnsCatalog`,
`TablePrivilegesCatalog`, `ColumnPrivilegesCatalog`) for `SQL_TRUE` only. They
keep their reported rows, column layouts, and `SQL_FALSE` behavior; their
catalog and schema identifiers are reconciled with the mock sidecar
(`flex_odbc_test` and `dbo`) through `TableCatalog.identifierMatches`.
`SQLProcedures` and `SQLProcedureColumns` remain out of scope and keep their
current rows, catalogs, and tests. The wire layer continues to forward the
filters verbatim and to serve the catalog rows with the existing paging,
cursor, and diagnostic behavior. The identity strings are exactly
`flex_odbc_test` and `dbo`; no row count, schema/column descriptor, or SQLSTATE
changes.

- `SQLTables`: `catalog`, `schema`, and `table` are search patterns; `tableType`
  is the comma-separated value list with an empty list applying no restriction.
- `SQLColumns`: `catalog` is a literal value; `schema`, `table`, and `column`
  are search patterns.
- `SQLPrimaryKeys`: `catalog`, `schema`, and `table` are literal values; the
  table name is required (the host already rejects a null table with `HY009`).
- `SQLForeignKeys`: all six names are literal values; a null catalog/schema is
  unconstrained, and a non-null one must equal `flex_odbc_test`/`dbo`. A null
  table selects one of the reference's modes; both null yields no rows at the
  model (the host rejects them with `HY009`).
- `SQLStatistics` (`SQL_TRUE`): `catalog`, `schema`, and `table` are identifier
  arguments. The catalog identifier matches `flex_odbc_test`, the schema
  identifier matches `dbo`, and the table identifier matches `customers` or
  `orders`. Rows stay as reported: two rows per matching table with
  `TABLE_CAT` and `TABLE_SCHEM` NULL (the table statistic and the unique
  primary-key index).
- `SQLSpecialColumns` (`SQL_TRUE`): `catalog`, `schema`, and `table` are
  identifier arguments matching the same identity. Only `SQL_BEST_ROWID` with
  `SQL_SCOPE_CURROW` returns the primary-key column; the eight reference columns
  have no catalog or schema column and keep their current values.
- `SQLTablePrivileges` (`SQL_TRUE`): `catalog`, `schema`, and `table` are
  identifier arguments matching the same identity. Rows stay as reported: five
  privileges per matching table with `TABLE_CAT` NULL and `TABLE_SCHEM` `dbo`.
- `SQLColumnPrivileges` (`SQL_TRUE`): `catalog`, `schema`, `table`, and
  `column` are identifier arguments matching the same identity. Rows stay as
  reported: four privileges per matching column with `TABLE_CAT` NULL and
  `TABLE_SCHEM` `dbo`, ordered by table, column, and privilege.

For the original four catalogs, pattern matching uses the existing `%` (zero
or more) and `_` (exactly one) matcher under `SQL_FALSE`. A null filter is
unconstrained; a zero-length filter matches only an empty name, so it selects
no sample row because every row has the identity catalog/schema. Literal
filters are case-sensitive equality, so `%` and `_` match themselves.

For the four reconciled catalogs, the `SQL_TRUE` identifier matcher is
`TableCatalog.identifierMatches`: a nondelimited value drops trailing spaces
and folds case-insensitively; a `"`-delimited value is literal and
case-sensitive after outer-space trim; `%` and `_` are literal characters; a
zero-length identifier matches only the empty name. A null identifier argument
is rejected by the full backend with `HY009` before the model runs; the model
methods return no rows for a null or unmatched identifier.

`SQL_ATTR_METADATA_ID` was not modeled by the original four catalogs; they
assume the default `SQL_FALSE`, which is the pattern/literal behavior above.
Phase 5 adds statement/connection support and the `SQL_TRUE` identifier
semantics to the Java full backend
(`docs/test-specs/phase-5/sql-attributes.md`). The four reconciled catalogs
apply those semantics under `SQL_TRUE` and keep the catalog-less sample under
`SQL_FALSE` (`StatisticsCatalog` and `SpecialColumnsCatalog` require a null
catalog and null schema; `TablePrivilegesCatalog` and
`ColumnPrivilegesCatalog` require a null catalog and `dbo` schema, with their
pattern/literal rules unchanged).

## Implementation

The implementation is the coder's; this fixture pins the behavior only.

1. `TableCatalog.rows` reports `TABLE_CAT = flex_odbc_test` and
   `TABLE_SCHEM = dbo` and matches catalog/schema/table as patterns and
   `tableType` as a value list.
2. `ColumnCatalog.rows` reports the same identity and matches the catalog as a
   literal and schema/table/column as patterns.
3. `PrimaryKeyCatalog.rows` reports `TABLE_CAT`/`TABLE_SCHEM` identity and
   matches all three filters literally; `ForeignKeyCatalog.rows` reports
   `PKTABLE_CAT`/`PKTABLE_SCHEM`/`FKTABLE_CAT`/`FKTABLE_SCHEM` identity and
   matches all six filters literally with the existing mode selection.
4. The H2 in-memory database resolves `"flex_odbc_test"."dbo"."customers"` (set
   the database name or create an alias) while every existing `H2BackendTest`
   invariant stays green: lower-cased identifiers and `dbo`, the
   `jdbc:h2:mem:flex_odbc_` URL prefix, the absence of `DB_CLOSE_DELAY`, and
   one independent database per load. Probed on this branch with H2 2.3.232:
   the URL setting `;IGNORE_CATALOGS=TRUE` resolves the catalog part while the
   database keeps its unique `flex_odbc_<n>` name, and `;NAME=...` is not a
   supported setting. That is one way to satisfy both this requirement and the
   URL/independence invariants; the mechanism is the coder's choice.
5. `StatisticsCatalog.rows` and `SpecialColumnsCatalog.rows` switch their
   `SQL_TRUE` catalog/schema checks from `identifierMatchesAbsent` to
   `identifierMatches` against `flex_odbc_test` and `dbo`. `TablePrivilegesCatalog.rows`
   and `ColumnPrivilegesCatalog.rows` keep their existing schema identifier
   match against `dbo` and switch the catalog check from
   `identifierMatchesAbsent` to `identifierMatches` against `flex_odbc_test`.
   Their row construction and `SQL_FALSE` branches are unchanged.
6. Wire behavior, attribute pass-through, and every other catalog are
   unchanged.

## Tests

One line per scenario. All are in-process JUnit 5 tests; none is a captured
`ScenarioDefinition`.

| # | Scenario | File | What it proves |
|---|---|---|---|
| 1 | `tableRowsReportTheCatalogAndSchema` | `model/CatalogIdentityTest` | `SQLTables` rows carry `flex_odbc_test`/`dbo`; `customers` and `orders` are `TABLE` with NULL `REMARKS` |
| 2 | `tableFiltersMatchTheIdentity` | `model/CatalogIdentityTest` | exact identity catalog/schema/table filters return rows; a wrong catalog or schema returns none |
| 3 | `tableFiltersAreSearchPatterns` | `model/CatalogIdentityTest` | catalog/schema/table `%` and `_` patterns, the `TABLE`/`VIEW`/empty value list, and a non-matching table pattern |
| 4 | `tableZeroLengthFiltersMatchOnlyTheEmptyName` | `model/CatalogIdentityTest` | `""` catalog/schema/table select nothing because the identity is non-empty |
| 5 | `columnRowsReportTheCatalogAndSchema` | `model/CatalogIdentityTest` | `SQLColumns` rows carry `flex_odbc_test`/`dbo` and keep the 14 columns and their types |
| 6 | `columnFiltersMatchTheIdentity` | `model/CatalogIdentityTest` | exact identity catalog/schema/table filters return rows; a wrong catalog or schema returns none |
| 7 | `columnSchemaTableAndColumnAreSearchPatterns` | `model/CatalogIdentityTest` | schema `d%`, table `c%`, and column `%e%` patterns select the expected columns |
| 8 | `columnCatalogIsLiteral` | `model/CatalogIdentityTest` | `flex%` and `FLEX_ODBC_TEST` do not match the literal catalog |
| 9 | `columnZeroLengthFiltersMatchOnlyTheEmptyName` | `model/CatalogIdentityTest` | `""` catalog/schema/table/column select nothing |
| 10 | `primaryKeyRowsReportTheCatalogAndSchema` | `model/CatalogIdentityTest` | `SQLPrimaryKeys` rows carry `flex_odbc_test`/`dbo` |
| 11 | `primaryKeyExactFiltersMatch` | `model/CatalogIdentityTest` | exact identity catalog/schema/table filters return the key; a wrong value returns none |
| 12 | `primaryKeyFiltersAreLiteral` | `model/CatalogIdentityTest` | `flex%`, `d%`, `c%`, and `_ustomers` match nothing because all names are literal |
| 13 | `primaryKeyZeroLengthFiltersMatchOnlyTheEmptyName` | `model/CatalogIdentityTest` | `""` catalog/schema/table and a null table select nothing |
| 14 | `primaryKeyNullCatalogAndSchemaAreUnconstrained` | `model/CatalogIdentityTest` | null catalog/schema with a table still returns its key |
| 15 | `foreignKeyRowsReportTheCatalogAndSchema` | `model/CatalogIdentityTest` | `SQLForeignKeys` rows carry `flex_odbc_test`/`dbo` in the PK and FK catalog/schema columns |
| 16 | `foreignKeyExactFiltersMatch` | `model/CatalogIdentityTest` | exact identity filters match in PK mode, FK mode, and both-table mode |
| 17 | `foreignKeyFiltersAreLiteral` | `model/CatalogIdentityTest` | `flex%`, `d%`, and `c%` match nothing; a wrong literal catalog returns none on either table |
| 18 | `foreignKeyZeroLengthFiltersMatchOnlyTheEmptyName` | `model/CatalogIdentityTest` | `""` catalog/schema selects nothing |
| 19 | `foreignKeyNullCatalogAndSchemaAreUnconstrained` | `model/CatalogIdentityTest` | null catalog/schema keep both table-selected modes working |
| 20 | `foreignKeyRequiresAtLeastOneTableName` | `model/CatalogIdentityTest` | both table names null, or a non-matching pair, yields no rows |
| 21 | `getTablesReturnsTheSampleCatalog` (revised) | `backend/H2WireBackendTest` | wire `SQLTables` cells 0/1 are `flex_odbc_test`/`dbo` |
| 22 | `getTablesCatalogAndSchemaAreSearchPatterns` (new) | `backend/H2WireBackendTest` | wire `SQLTables` honors the exact and `%` catalog/schema filters and rejects a wrong name |
| 23 | `getTablesTreatsAnEmptyFilterAsTheEmptyString` (revised) | `backend/H2WireBackendTest` | `""` catalog selects nothing; `%` schema selects both tables |
| 24 | `getColumnsReturnsTheSampleCatalog` (revised) | `backend/H2WireBackendTest` | wire `SQLColumns` cells 0/1 are the identity; the drained result is all 14 rows |
| 25 | `getColumnsCatalogIsLiteralAndSchemaIsAPattern` (new) | `backend/H2WireBackendTest` | wire `SQLColumns` matches the literal catalog and the `d%` schema pattern (drained totals), and rejects `flex%` |
| 26 | `getColumnsTreatsAnEmptyFilterAsTheEmptyString` (revised) | `backend/H2WireBackendTest` | `""` catalog selects nothing; `%` schema drains to all 14 columns |
| 27 | `getPrimaryKeysReturnsTheSampleKeys` (revised) | `backend/H2WireBackendTest` | wire `SQLPrimaryKeys` cells 0/1 are the identity |
| 28 | `getPrimaryKeyTableIsLiteral` (revised) | `backend/H2WireBackendTest` | exact identity filters return the key; `flex%`, `d%`, `""`, and a wrong literal select nothing |
| 29 | `getForeignKeysReturnsTheSamplePair` (revised) | `backend/H2WireBackendTest` | wire `SQLForeignKeys` cells 0/1/4/5 are the identity |
| 30 | `getForeignKeyTableIsLiteralAndModeSelecting` (revised) | `backend/H2WireBackendTest` | exact identity filters match in both modes; `%` patterns and wrong literals select nothing; the `dbo`/`orders` FK mode now returns the pair |
| 31 | `threePartCatalogQualifiedSqlExecutes` (new) | `backend/H2WireBackendTest` | `select customer_id from "flex_odbc_test"."dbo"."customers" order by customer_id` executes on H2 and returns the fixture rows |
| 32 | `statisticsTrueMatchesTheReconciledIdentity` (new) | `model/CatalogIdentityTest` | `SQLStatistics` under `SQL_TRUE` matches catalog `flex_odbc_test`, schema `dbo`, and table identifier (case-insensitive/trailing-trim, quoted literal); `%`/`_` are literal; empty/null identifiers return no rows; rows keep NULL catalog/schema; `SQL_FALSE` unchanged |
| 33 | `specialColumnsTrueMatchesTheReconciledIdentity` (new) | `model/CatalogIdentityTest` | `SQLSpecialColumns` under `SQL_TRUE` matches the same reconciled identity; quoted wrong case, `%`/`_`, empty/null identifiers, invalid identifier type, and other scope return no rows; rows keep the 8-column shape; `SQL_FALSE` unchanged |
| 34 | `tablePrivilegesTrueMatchesTheReconciledIdentity` (new) | `model/CatalogIdentityTest` | `SQLTablePrivileges` under `SQL_TRUE` matches the same reconciled identity; quoted wrong case, `%`/`_`, empty/null identifiers return no rows; rows keep NULL catalog and `dbo` schema; `SQL_FALSE` unchanged |
| 35 | `columnPrivilegesTrueMatchesTheReconciledIdentity` (new) | `model/CatalogIdentityTest` | `SQLColumnPrivileges` under `SQL_TRUE` matches the same reconciled identity on all four names; quoted wrong case, `%`/`_`, empty/null identifiers return no rows; rows keep NULL catalog and `dbo` schema; `SQL_FALSE` unchanged |
| 36 | `remainingCatalogsApplyIdentifierSemantics` (revised) | `backend/CatalogMetadataIdTest` | the four reconciled catalogs match `flex_odbc_test`/`dbo` and identifier table/column names, reject wrong-quoted/`%`/`_`/empty values, and keep `SQL_FALSE`; primary/foreign keys, procedures, and procedure columns keep their prior identifier rules |
| 37 | `reconciledCatalogsServeMockRowsUnderTrue` (new) | `backend/CatalogMetadataIdTest` | the full Java backend returns mock-identical row counts and cell values for the four catalogs under `SQL_TRUE` (2/1/5/4 rows); statistics (2) and special columns (1) fit one page, while the table-privilege, column-privilege, and `SQL_FALSE` table-privilege results assert a 2-row first page with `hasMore` (the Java `PagePolicy.PAGE_ROWS` page size) and drain the remaining pages with `backend.fetch` before asserting 5/4/5 rows; zero rows for empty/quoted-empty/`%` queries; keeps the `SQL_FALSE` catalog-less sample and cell assertions |
| 38 | `backendResolvesScopeAndRejectsNullIdentifiersUnderTrue` (revised) | `backend/CatalogMetadataIdTest` | every null identifier argument position of the four reconciled catalogs (and the other catalogs) is `HY009` under `SQL_TRUE`; statement override/inheritance behavior unchanged |

Unchanged and kept green: `getTablesPagesWithFetch`,
`getTablesRequiresConnectedConnection`, `getTablesClearsThePreparedStatement`,
`getColumnsAppliesTheTableAndColumnFilters`, `getColumnsPagesWithFetch`,
`getColumnsRequiresConnectedConnection`, `getColumnsClearsThePreparedAndTableState`,
the existing `SQL_FALSE` statistics/procedures/special-columns/privileges tests
in `H2WireBackendTest`, the batch/cursor/attribute/parameter tests in
`H2WireBackendTest`, `CatalogSeamParityTest`, `WireBackendParityTest`,
`H2BackendTest` (including the URL and per-load independence invariants),
`H2QueryPathTest`, `H2ProceduresEscapesTest`, `H2QueryFixtureCoverageTest`, and
the controller/server tests.

## Expected outcomes

| # | Expected |
|---|---|
| 1 | two rows, each `(flex_odbc_test, dbo, <table>, TABLE, NULL)` |
| 2 | `(identity, identity, null)` and `(identity, identity, customers)` return 2 and 1; wrong catalog/schema return 0 |
| 3 | `flex%`/`d%`/`%` returns 2; `_ustomers` returns 1; `customers_` returns 0; `TABLE` and `""` return 2; `VIEW` returns 0 |
| 4 | all three `""` filters return 0 rows |
| 5 | 14 rows; the first is `(flex_odbc_test, dbo, customers, customer_id, ...)` with the unchanged 18-column descriptor |
| 6 | exact identity filters return 14 (or 7 for `customers`); wrong names return 0 |
| 7 | `d%` returns 14; `c%` returns 7; `(customers, %e%)` returns 5 |
| 8 | `flex%` and `FLEX_ODBC_TEST` return 0 rows |
| 9 | every `""` filter returns 0 rows |
| 10 | one row `(flex_odbc_test, dbo, customers, customer_id, 1, PK_customers)` |
| 11 | exact identity/table returns 1; each wrong value returns 0 |
| 12 | each pattern spells a literal that matches no key, so 0 rows |
| 13 | each `""` and a null table return 0 rows |
| 14 | null catalog/schema returns the `customers` and `orders` keys |
| 15 | one row with `flex_odbc_test`/`dbo` in columns 0, 1, 4, and 5 |
| 16 | each exact mode returns the one `customers`→`orders` relationship |
| 17 | each literal-tested wildcard or wrong catalog returns 0 rows |
| 18 | each `""` catalog/schema returns 0 rows |
| 19 | PK mode and FK mode each return the relationship |
| 20 | all three no-mode/no-match cases return 0 rows |
| 21 | cells 0/1 are `flex_odbc_test` and `dbo` |
| 22 | exact and `flex%`/`d%` filters return 2; a wrong catalog/schema returns 0 |
| 23 | `""` catalog returns 0; `%` schema returns 2 rows |
| 24 | cells 0/1 are the identity; the drained result is all 14 rows |
| 25 | exact identity and `d%` drain to 14 rows; `flex%` and a wrong schema return 0 |
| 26 | `""` catalog returns 0; `%` schema drains to 14 rows |
| 27 | cells 0/1 are the identity |
| 28 | exact identity returns 1; `c%`, `""`, `flex%`, `d%`, and wrong literals return 0 |
| 29 | cells 0/1/4/5 are the identity |
| 30 | each correct mode returns 1; `c%`, `flex%`, `d%`, a wrong catalog, and an inconsistent pair return 0 |
| 31 | `SQL_SUCCESS`; one `customer_id` column; 2 rows starting at 1 |
| 32 | case-insensitive/trailing-trim and quoted identifiers for `customers`/`orders` return 2 rows with NULL catalog/schema, table statistic `TYPE` 0 and index `PK_*` rows; `"CUSTOMERS"`, `%`, `customer_`, `customer_%`, empty, quoted-empty, and null identifiers return 0; `SQL_FALSE` null/null `customers` returns 2, while a non-null catalog returns 0 |
| 33 | case-insensitive/trailing-trim and quoted identifiers return 1 row (`customer_id` or `order_id`) with unchanged 8 cells; wrong quoted case, wrong schema case, `%`, `custom%`, `customer_`, empty/null identifiers, identifier type 2, and scope 1 return 0; `SQL_FALSE` null/null returns 1 |
| 34 | case-insensitive/trailing-trim and quoted identifiers return 5 privilege rows (`DELETE` through `UPDATE`) with NULL catalog and `dbo` schema/grantor/grantee; wrong quoted case, `%`, `c%`, `customer_`, empty/null identifiers return 0; `SQL_FALSE` null/`d%`/`customer_` returns 5 |
| 35 | case-insensitive/trailing-trim and quoted identifiers return 4 privilege rows (`INSERT` through `UPDATE`) with NULL catalog, `dbo` schema, and the matched column; `"ACTIVE"`, `"CUSTOMERS"`, `"DBO"`, wildcards, empty, and null identifiers return 0; `SQL_FALSE` null/`dbo`/`customers`/`name` returns 4 |
| 36 | the four catalogs match `flex_odbc_test`/`dbo` under `SQL_TRUE` and reject wrong-quoted, wildcard, and empty values; primary/foreign keys, procedures, and procedure columns keep the previously pinned identifier results; each `SQL_FALSE` contrast returns the catalog-less sample |
| 37 | backend returns 2 statistics rows and 1 special-column row (`customer_id`) from their single page; the table-privilege, column-privilege, and `SQL_FALSE` table-privilege responses start with a 2-row page and `hasMore`, then drain via `backend.fetch` to 5 rows (NULL catalog, `dbo`), 4 rows (NULL catalog, `dbo`, `customer_id`), and 5 `SQL_FALSE` rows; empty, quoted-empty, and `%` queries return 0; `SQL_FALSE` null/null statistics returns 2 |
| 38 | each null catalog/schema/table (and column) identifier for statistics, special columns, table privileges, and column privileges returns `HY009` under `SQL_TRUE`; the statement override, connection override, and child-statement inheritance checks stay green |

## Test pin (normative)

This fixture is **test-first**. With the fixture in place and before the
implementation, `test-compile` passes and the focused run is red only on the
scenarios below.

Measured on this branch before the implementation (fixture commit
`bc9525ed`; the review revision does not change the oracle or this capture):

```text
mvn -B -q -f samples\java-sample\pom.xml test-compile
  PASS

mvn -B -q -f samples\java-sample\pom.xml test "-Dtest=CatalogIdentityTest,H2WireBackendTest"
  H2WireBackendTest:   Tests run: 95,  Failures: 11, Errors: 0
  CatalogIdentityTest: Tests run: 20,  Failures: 10, Errors: 0
  Total:               Tests run: 115, Failures: 21, Errors: 0
```

Red scenarios and their first error line:

```text
H2WireBackendTest.getTablesReturnsTheSampleCatalog
  expected: <flex_odbc_test> but was: <>
H2WireBackendTest.getTablesCatalogAndSchemaAreSearchPatterns
  expected: <2> but was: <0>
H2WireBackendTest.getTablesTreatsAnEmptyFilterAsTheEmptyString
  expected: <2> but was: <0>
H2WireBackendTest.getColumnsReturnsTheSampleCatalog
  expected: <flex_odbc_test> but was: <>
H2WireBackendTest.getColumnsCatalogIsLiteralAndSchemaIsAPattern
  expected: <14> but was: <0>
H2WireBackendTest.getColumnsTreatsAnEmptyFilterAsTheEmptyString
  expected: <14> but was: <0>
H2WireBackendTest.getPrimaryKeysReturnsTheSampleKeys
  expected: <flex_odbc_test> but was: <>
H2WireBackendTest.getPrimaryKeyTableIsLiteral
  expected: <1> but was: <0>
H2WireBackendTest.getForeignKeysReturnsTheSamplePair
  expected: <flex_odbc_test> but was: <>
H2WireBackendTest.getForeignKeyTableIsLiteralAndModeSelecting
  expected: <1> but was: <0>
H2WireBackendTest.threePartCatalogQualifiedSqlExecutes
  Schema "flex_odbc_test" not found; SQL statement:
  select customer_id from "flex_odbc_test"."dbo"."customers" order by customer_id
  [90079-232] ==> expected: <true> but was: <false>
CatalogIdentityTest.tableRowsReportTheCatalogAndSchema
  expected: <flex_odbc_test> but was: <null>
CatalogIdentityTest.tableFiltersMatchTheIdentity
  expected: <2> but was: <0>
CatalogIdentityTest.tableFiltersAreSearchPatterns
  expected: <2> but was: <0>
CatalogIdentityTest.columnRowsReportTheCatalogAndSchema
  expected: <flex_odbc_test> but was: <null>
CatalogIdentityTest.columnFiltersMatchTheIdentity
  expected: <14> but was: <0>
CatalogIdentityTest.columnSchemaTableAndColumnAreSearchPatterns
  expected: <14> but was: <0>
CatalogIdentityTest.primaryKeyRowsReportTheCatalogAndSchema
  expected: <flex_odbc_test> but was: <null>
CatalogIdentityTest.primaryKeyExactFiltersMatch
  expected: <1> but was: <0>
CatalogIdentityTest.foreignKeyRowsReportTheCatalogAndSchema
  expected: <flex_odbc_test> but was: <null>
CatalogIdentityTest.foreignKeyExactFiltersMatch
  expected: <1> but was: <0>
```

Every other test in the two classes (84 wire and 10 model) passes. The
21-failure capture above is the test-first pin recorded against the fixture
commit; it is not regenerated.

### Review revisions

Round 1 kept the oracle unchanged and corrected test mechanics only:

- **Page size.** `PagePolicy.PAGE_ROWS` is 2, so a catalog first page holds at
  most 2 rows. The two `SQLColumns` identity/pattern scenarios now drain the
  result with `collectColumns(...)` before asserting the 14-row total instead
  of reading a single page.
- **Active-statement gate.** A catalog call leaves its statement slot active,
  and a different statement id is rejected while it is held. Every scenario
  that uses more than one statement id now calls `freeStmt` after each catalog
  call, matching the unchanged `getColumnsAppliesTheTableAndColumnFilters`
  pattern. The gate itself is unchanged.
- The identity strings, per-function filter semantics, totals (2 tables,
  14 columns, 1 key, 1 FK), null/zero-length behavior, and the red capture are
  unchanged. With the implementation in place, the focused suite
  (`CatalogIdentityTest,H2WireBackendTest`, 115 tests) and the full JUnit suite
  are green.

### Phase 5 closeout test pin

For the Phase 5 closeout (`DEF-2026-12-23-java-catalog-identity-statistics-privileges`),
measured on this branch before the four-model implementation:

```text
mvn -B -q -f samples\java-sample\pom.xml test-compile
  PASS

mvn -B -f samples\java-sample\pom.xml test "-Dtest=CatalogIdentityTest,CatalogMetadataIdTest,H2WireBackendTest"
  H2WireBackendTest:    Tests run: 102, Failures: 0, Errors: 0
  CatalogIdentityTest:  Tests run: 31,  Failures: 4, Errors: 0
  CatalogMetadataIdTest: Tests run: 4, Failures: 2, Errors: 0
  Total:                Tests run: 137, Failures: 6, Errors: 0
```

Red scenarios and their first error line:

```text
CatalogIdentityTest.statisticsTrueMatchesTheReconciledIdentity
  expected: <2> but was: <0>
CatalogIdentityTest.specialColumnsTrueMatchesTheReconciledIdentity
  expected: <1> but was: <0>
CatalogIdentityTest.tablePrivilegesTrueMatchesTheReconciledIdentity
  expected: <5> but was: <0>
CatalogIdentityTest.columnPrivilegesTrueMatchesTheReconciledIdentity
  expected: <4> but was: <0>
CatalogMetadataIdTest.remainingCatalogsApplyIdentifierSemantics
  expected: <2> but was: <0>
CatalogMetadataIdTest.reconciledCatalogsServeMockRowsUnderTrue
  expected: <2> but was: <0>
```

Scenarios 1-31 and 38, the existing `SQL_FALSE` tests in
`H2WireBackendTest`, and the HY009/override tests are green before the
four-model change. After the coder's change all 38 scenarios run green.

Round 1 fixture revision (coder-raised test staging defect): the Java backend
pages at `PagePolicy.PAGE_ROWS` = 2 regardless of a larger `MAX_ROWS`, so
scenario 37's `reconciledCatalogsServeMockRowsUnderTrue` now asserts the first
2-row page with `hasMore` for the table-privilege, column-privilege, and
`SQL_FALSE` table-privilege results and drains the rest with `backend.fetch`
before asserting the 5/4/5 totals; statistics (2 rows) and special columns
(1 row) remain single-page. Cell assertions and the `SQL_FALSE` contrast are
unchanged, and no model, host, mock, or replay baseline changes.

## Replay plan

- `DriverApi` methods needed: none; this task does not touch the harness.
- New `ScenarioDefinition`s: none. Every scenario is an in-process JUnit test,
  so none carries a `replay`/`portability` value. Classification for all 38
  scenarios is **n/a** (not `flex`, not `portable`, not `dm`, not `server`);
  nothing enters the golden replay set or `PENDING_REPLAY`.
- `REQUIRED_SCENARIOS` entries added or removed: none.
- `PENDING_REPLAY` entries added or removed: none. `docs/archive/deferred.md` has no
  entry for this fixture; no capture or reference conflict exists.
- `DEF-2026-12-23-java-catalog-identity-statistics-privileges` is closed by
  scenarios 32-38 in `CatalogIdentityTest` and `CatalogMetadataIdTest`; these
  are Java sample JUnit tests, not replay scenarios. The grouped task's other
  two closures (`DEF-2026-12-23-sql-attr-metadata-id-all-special-values` and
  `DEF-2026-12-23-odbc-async-adr-0002-amendment`) and their test mapping are in
  `docs/test-specs/phase-5/sql-attributes.md` §Replay plan.
- Per-scenario outcome, before the Phase 5 closeout model change: scenarios
  1-31 and 38 are green in the current tree (the original fixture's
  implementation is already present); scenarios 32-37 are red as listed in the
  closeout pin above. Scenarios 32-37 are the new reconciled-identity model and
  backend assertions; scenario 38 pins the unchanged backend HY009 and scope
  behavior.
- Per-scenario outcome, after implementation: all 38 run green.
- Assertions: the Java tests are the oracle; no capture, mock, SQL Server
  baseline, or `test-data/expected/*` file is involved.
- Every existing flex/portable scenario in the repository stays green; this
  task adds none and changes no wire text.

## Acceptance commands

Run from the lane worktree root in PowerShell:

```powershell
mvn -B -q -f samples\java-sample\pom.xml test-compile
mvn -B -q -f samples\java-sample\pom.xml test "-Dtest=CatalogIdentityTest,CatalogMetadataIdTest,H2WireBackendTest"
mvn -B -q -f samples\java-sample\pom.xml test
```

Before implementation, the first command passes and the focused run fails only
on scenarios 32-37. After implementation, all three commands pass. The coder
keeps the existing `H2BackendTest` URL/independence invariants green.

## Conflicts resolved

- **ADR 0015 §7 three-part note.** ADR 0015 §7 says the quoted three-part names
  are "Power BI DirectQuery translation corpus, mock-only. Java does not claim
  DirectQuery support." The task goal explicitly requires the Java H2 catalog to
  resolve `"flex_odbc_test"."dbo"."customers"` for the catalog identity, so this
  fixture follows the task. The ADR wording is the architect's to reconcile;
  the Java sample still makes no DirectQuery capability claim, and no wire
  behavior changes.
- **SQLPrimaryKeys case wording.** The page says a non-`METADATA_ID`
  `CatalogName` is case-sensitive while `SchemaName`/`TableName` are literal but
  "case is not significant", whereas the `SQLForeignKeys` page makes every
  literal name case-sensitive. The repo rule does not specify case. The fixture
  pins exact literal equality and does not exercise case for primary keys; all
  sample names are lowercase, so no scenario depends on the difference.
- **`SQL_ATTR_METADATA_ID`.** The reference defines identifier treatment when
  it is `SQL_TRUE`. The original phase-0 fixture assumed the default
  `SQL_FALSE` pattern/literal behavior and sets no attribute; phase 5 implements
  the attribute at statement and connection scope in the host, mock, and Java
  full backend (`docs/test-specs/phase-5/sql-attributes.md`). The closeout
  reconciles the four remaining sample catalogs under `SQL_TRUE`: their
  catalog/schema identifiers match the mock's `flex_odbc_test`/`dbo` via
  `TableCatalog.identifierMatches`, while their row values and `SQL_FALSE`
  branches stay unchanged (scenarios 32-38).
- **Statistics/special-columns/privilege row values.** The architect's
  reconciliation decision is that the Java sample keeps the row values the mock
  sidecar reports: statistics rows have NULL `TABLE_CAT`/`TABLE_SCHEM`; special
  columns has no catalog/schema columns; table-privileges and column-privileges
  rows have NULL `TABLE_CAT` and `dbo` `TABLE_SCHEM`. Only the `SQL_TRUE`
  identifier matching changes.
- No SQL Server capture and no reference ambiguity are involved;
  `test-data/expected/*`, the SQL Server baseline, the mock, the harness,
  `sdk/`, and `proto/` are untouched.
