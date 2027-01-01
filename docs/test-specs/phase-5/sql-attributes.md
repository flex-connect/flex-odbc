# Statement and connection attributes (Phase 5)

## Reference

- [SQLSetStmtAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17)
  (fetched 2026-12-11; re-fetched 2026-12-23 for `SQL_ATTR_METADATA_ID`, `SQL_ATTR_MAX_LENGTH`, and `SQL_ATTR_ASYNC_ENABLE`)
- [SQLGetStmtAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetstmtattr-function?view=sql-server-ver17)
  (fetched 2026-12-11; re-fetched 2026-12-23)
- [SQLFreeHandle function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreehandle-function?view=sql-server-ver17)
- [SQLSetConnectAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetconnectattr-function?view=sql-server-ver17)
  (fetched 2026-12-23 for `SQL_ATTR_METADATA_ID` and `SQL_ATTR_ASYNC_ENABLE`)
- [SQLGetConnectAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetconnectattr-function?view=sql-server-ver17)
  (fetched 2026-12-23)
- [SQLCompleteAsync function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcompleteasync-function?view=sql-server-ver17)
  (fetched 2026-12-23)
- [Asynchronous Execution (Polling Method)](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/asynchronous-execution-polling-method?view=sql-server-ver17)
  (fetched 2026-12-23)
- [SQLGetData function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17)
  (fetched 2026-12-23 for the `SQL_ATTR_MAX_LENGTH` steps)
- [SQLFetch function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17)
  (fetched 2026-12-23 for the `SQL_ATTR_MAX_LENGTH` steps)
- [SQLBindCol function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17)
  (fetched 2026-12-23)
- [SQLGetInfo function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  (fetched 2026-12-23 for the `SQL_ASYNC_MODE` rows and Returns/SQLSTATE)
- [Arguments in Catalog Functions](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/arguments-in-catalog-functions?view=sql-server-ver17),
  [Identifier Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/identifier-arguments?view=sql-server-ver17),
  [Pattern Value Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/pattern-value-arguments?view=sql-server-ver17),
  [Ordinary Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/ordinary-arguments?view=sql-server-ver17), and
  [Value List Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/value-list-arguments?view=sql-server-ver17)
  — the identifier/pattern/ordinary/value-list taxonomy under `SQL_ATTR_METADATA_ID` (fetched 2026-12-23).
- The ten catalog reference pages, for the per-function argument notes and `HY009` rows (fetched 2026-12-23):
  [SQLTables](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqltables-function?view=sql-server-ver17),
  [SQLColumns](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolumns-function?view=sql-server-ver17),
  [SQLPrimaryKeys](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprimarykeys-function?view=sql-server-ver17),
  [SQLForeignKeys](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlforeignkeys-function?view=sql-server-ver17),
  [SQLStatistics](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlstatistics-function?view=sql-server-ver17),
  [SQLSpecialColumns](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlspecialcolumns-function?view=sql-server-ver17),
  [SQLProcedures](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprocedures-function?view=sql-server-ver17),
  [SQLProcedureColumns](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprocedurecolumns-function?view=sql-server-ver17),
  [SQLTablePrivileges](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqltableprivileges-function?view=sql-server-ver17),
  [SQLColumnPrivileges](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolumnprivileges-function?view=sql-server-ver17).
- Windows SDK `um/sql.h` and `um/sqlext.h` (10.0.26100.0) — the attribute
  identifiers and their values.
- [ADR 0012 — Attribute pass-through to the sidecar](../../adr/0012-attribute-passthrough.md)
  — the host-owned/forwarded split and the wire contract this slice implements.

The ANSI statement entrypoints and their `...W` forms are both implemented and
behaviorally identical because no accepted statement attribute is
character-valued (`wide-attributes.md`, decision 4). The ANSI connection forms
and their `...W` forms now follow the same ADR 0012 split:
`5-sql-connect-attr-sidecar-passthrough` reuses the landed
`SetAttributeRequest`/`GetAttributeRequest` messages with
`scope = ATTRIBUTE_SCOPE_CONNECTION` and a per-connection sidecar store. No
proto message, vocabulary, or SQL Server capture is added.

The connection pages were fetched again on 2026-12-11 and their verbatim
Returns/SQLSTATE/argument-rule digest is the one already in
`wide-attributes.md` §Reference digest (lines 44-236). It is verified and reused
here rather than duplicated; this spec names the digest rows it relies on.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

The two connection pages' verbatim digest (Returns, SQLSTATE, and applicable
argument rules) is the one in `wide-attributes.md` §Reference digest, verified
against the pages on 2026-12-11 and reused here rather than duplicated. The
connection design below cites its rows (`24000`, `HY009`, `HY090`, `HY092`,
`HY024`, `HYC00`, `HYT01`, `08S01`, and the `SQL_ATTR_PACKET_SIZE` `HY011`).

### SQLSetStmtAttr

#### Returns

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE

When **SQLSetStmtAttr** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLSetStmtAttr** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S02 | Option value changed | The driver did not support the value specified in *ValuePtr*, or the value specified in *ValuePtr* was invalid because of implementation working conditions, so the driver substituted a similar value. (**SQLGetStmtAttr** can be called to determine the temporarily substituted value.) The substitute value is valid for the *StatementHandle* until the cursor is closed, at which point the statement attribute reverts to its previous value. The statement attributes that can be changed are: SQL_ATTR_CONCURRENCY SQL_ATTR_CURSOR_TYPE SQL_ATTR_KEYSET_SIZE SQL_ATTR_MAX_LENGTH SQL_ATTR_MAX_ROWS SQL_ATTR_QUERY_TIMEOUT SQL_ATTR_ROW_ARRAY_SIZE SQL_ATTR_SIMULATE_CURSOR (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | The *Attribute* was SQL_ATTR_CONCURRENCY, SQL_ATTR_CURSOR_TYPE, SQL_ATTR_SIMULATE_CURSOR, or SQL_ATTR_USE_BOOKMARKS, and the cursor was open. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY009 | Invalid use of null pointer | The *Attribute* argument identified a statement attribute that required a string attribute, and the *ValuePtr* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLSetStmtAttr** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY011 | Attribute cannot be set now | The *Attribute* was SQL_ATTR_CONCURRENCY, SQL_ ATTR_CURSOR_TYPE, SQL_ ATTR_SIMULATE_CURSOR, or SQL_ ATTR_USE_BOOKMARKS, and the statement was prepared. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY017 | Invalid use of an automatically allocated descriptor handle | (DM) The *Attribute* argument was SQL_ATTR_IMP_ROW_DESC or SQL_ATTR_IMP_PARAM_DESC. (DM) The *Attribute* argument was SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC, and the value in *ValuePtr* was an implicitly allocated descriptor handle other than the handle originally allocated for the ARD or APD. |
| HY024 | Invalid attribute value | Given the specified *Attribute* value, an invalid value was specified in *ValuePtr*. (The Driver Manager returns this SQLSTATE only for connection and statement attributes that accept a discrete set of values, such as SQL_ATTR_ACCESS_MODE or SQL_ ATTR_ASYNC_ENABLE. For all other connection and statement attributes, the driver must verify the value specified in *ValuePtr*.) The *Attribute* argument was SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC, and *ValuePtr* was an explicitly allocated descriptor handle that is not on the same connection as the *StatementHandle* argument. |
| HY090 | Invalid string or buffer length | (DM) *\*ValuePtr* is a character string, and the *StringLength* argument was less than 0 but was not SQL_NTS. |
| HY092 | Invalid attribute/option identifier | (DM) The value specified for the argument *Attribute* was not valid for the version of ODBC supported by the driver. (DM) The value specified for the argument *Attribute* was a read-only attribute. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC statement attribute for the version of ODBC supported by the driver but was not supported by the driver. The *Attribute* argument was SQL_ATTR_ASYNC_ENABLE, and a call to **SQLGetInfo** with an *InfoType* of SQL_ASYNC_MODE returns SQL_AM_CONNECTION. The *Attribute* argument was SQL_ATTR_ENABLE_AUTO_IPD, and the value of the connection attribute SQL_ATTR_AUTO_IPD was SQL_FALSE. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| S1118 | Driver does not support asynchronous notification | If calling **SQLSetStmtAttr** to set SQL_ATTR_ASYNC_STMT_EVENT; asynchronous notification is not supported by the driver. |

#### Applicable argument rules

- "If *Attribute* is an ODBC-defined attribute and *ValuePtr* is an integer,
  *StringLength* is ignored."
- "Character strings pointed to by the *ValuePtr* argument of
  **SQLSetStmtAttr** have a length of *StringLength*."
- 01S02 substitution list: `SQL_ATTR_CONCURRENCY`, `SQL_ATTR_CURSOR_TYPE`,
  `SQL_ATTR_KEYSET_SIZE`, `SQL_ATTR_MAX_LENGTH`, `SQL_ATTR_MAX_ROWS`,
  `SQL_ATTR_QUERY_TIMEOUT`, `SQL_ATTR_ROW_ARRAY_SIZE`,
  `SQL_ATTR_SIMULATE_CURSOR`.
- 24000 and HY011 apply only to the four cursor-shaping attributes
  (`CONCURRENCY`, `CURSOR_TYPE`, `SIMULATE_CURSOR`, `USE_BOOKMARKS`) and only
  when a cursor is open / the statement is prepared.

Host-owned attribute rule, verbatim (ADR 0012 decision 2 — the host answers it
locally and sends no frame; it is not a forwarded attribute):

> **SQL_ATTR_CONCURRENCY (ODBC 2.0)** | An SQLULEN value that specifies the cursor concurrency: SQL_CONCUR_READ_ONLY = Cursor is read-only. No updates are allowed. SQL_CONCUR_LOCK = Cursor uses the lowest level of locking sufficient to ensure that the row can be updated. SQL_CONCUR_ROWVER = Cursor uses optimistic concurrency control, comparing row versions such as SQLBase ROWID or Sybase TIMESTAMP. SQL_CONCUR_VALUES = Cursor uses optimistic concurrency control, comparing values. The default value for SQL_ATTR_CONCURRENCY is SQL_CONCUR_READ_ONLY. This attribute cannot be specified for an open cursor. For more information, see [Concurrency Types](../develop-app/concurrency-types). If the SQL_ATTR_CURSOR_TYPE *Attribute* is changed to a type that does not support the current value of SQL_ATTR_CONCURRENCY, the value of SQL_ATTR_CONCURRENCY will be changed at execution time, and a warning issued when **SQLExecDirect** or **SQLPrepare** is called. If the driver supports the **SELECT FOR UPDATE** statement and such a statement is executed while the value of SQL_ATTR_CONCURRENCY is set to SQL_CONCUR_READ_ONLY, an error will be returned. If the value of SQL_ATTR_CONCURRENCY is changed to a value that the driver supports for some value of SQL_ATTR_CURSOR_TYPE but not for the current value of SQL_ATTR_CURSOR_TYPE, the value of SQL_ATTR_CURSOR_TYPE will be changed at execution time and SQLSTATE 01S02 (Option value changed) is issued when **SQLExecDirect** or **SQLPrepare** is called. If the specified concurrency is not supported by the data source, the driver substitutes a different concurrency and returns SQLSTATE 01S02 (Option value changed). For SQL_CONCUR_VALUES, the driver substitutes SQL_CONCUR_ROWVER, and vice versa. For SQL_CONCUR_LOCK, the driver substitutes, in order, SQL_CONCUR_ROWVER or SQL_CONCUR_VALUES. The validity of the substituted value is not checked until execution time. For more information about the relationship between SQL_ATTR_CONCURRENCY and the other cursor attributes, see [Cursor Characteristics and Cursor Type](../develop-app/cursor-characteristics-and-cursor-type).

Attribute rows, verbatim (in this merged slice `SQL_ATTR_ASYNC_ENABLE` and
`SQL_ATTR_MAX_LENGTH` are host-owned — see the semantics sections below and
the verbatim digest above; the remaining rows are forwarded):

> **SQL_ATTR_ASYNC_ENABLE (ODBC 1.0)** | A SQLULEN value that specifies whether a function called with the specified statement is executed asynchronously: SQL_ASYNC_ENABLE_OFF = Disable statement level asynchronous execution support (the default). SQL_ASYNC_ENABLE_ON = Enable statement level asynchronous execution support. ... Calling **SQLSetStmtAttr** to set SQL_ATTR_ASYNC_ENABLE when the SQL_ASYNC_MODE *InfoType* returns SQL_AM_CONNECTION returns SQLSTATE HYC00 (Optional feature not implemented).

> **SQL_ATTR_ENABLE_AUTO_IPD (ODBC 3.0)** | An SQLULEN value that specifies whether automatic population of the IPD is performed: SQL_TRUE = Turns on automatic population of the IPD after a call to **SQLPrepare**. SQL_FALSE = Turns off automatic population of the IPD after a call to **SQLPrepare**. ... The default value of the statement attribute SQL_ATTR_ENABLE_AUTO_IPD is SQL_FALSE.

> **SQL_ATTR_KEYSET_SIZE (ODBC 2.0)** | An SQLULEN that specifies the number of rows in the keyset for a keyset-driven cursor. If the keyset size is 0 (the default), the cursor is fully keyset-driven. If the keyset size is greater than 0, the cursor is mixed ... If the specified size exceeds the maximum keyset size, the driver substitutes that size and returns SQLSTATE 01S02 (Option value changed).

> **SQL_ATTR_MAX_LENGTH (ODBC 1.0)** | An SQLULEN value that specifies the maximum amount of data that the driver returns from a character or binary column. ... If the specified length is less than the minimum amount of data that the data source can return or greater than the maximum amount of data that the data source can return, the driver substitutes that value and returns SQLSTATE 01S02 (Option value changed).

> **SQL_ATTR_NOSCAN (ODBC 1.0)** | An SQLULEN value that indicates whether the driver should scan SQL strings for escape sequences: SQL_NOSCAN_OFF = The driver scans SQL strings for escape sequences (the default). SQL_NOSCAN_ON = The driver does not scan SQL strings for escape sequences. Instead, the driver sends the statement directly to the data source.

> **SQL_ATTR_SIMULATE_CURSOR (ODBC 2.0)** | An SQLULEN value that specifies whether drivers that simulate positioned update and delete statements guarantee that such statements affect only one single row. ... The default is SQL_SC_UNIQUE.

> **SQL_ATTR_USE_BOOKMARKS (ODBC 2.0)** | An SQLULEN value that specifies whether an application will use bookmarks with a cursor: SQL_UB_OFF = Off (the default) SQL_UB_VARIABLE = An application will use bookmarks with a cursor, and the driver will provide variable-length bookmarks if they are supported. ... To use bookmarks with a cursor, the application must specify this attribute with the SQL_UB_VARIABLE value before opening the cursor.

### SQL_ATTR_METADATA_ID (verbatim)

From the **SQLSetStmtAttr** page, the attribute row (its Returns and SQLSTATE rows,
including `HY024` and the `HY009` string-attribute row, are the digest above):

> **SQL_ATTR_METADATA_ID (ODBC 3.0)** | An SQLULEN value that determines how the string arguments of catalog functions are treated. If SQL_TRUE, the string argument of catalog functions are treated as identifiers. The case is not significant. For nondelimited strings, the driver removes any trailing spaces and the string is folded to uppercase. For delimited strings, the driver removes any leading or trailing spaces and takes whatever is between the delimiters literally. If one of these arguments is set to a null pointer, the function returns SQL_ERROR and SQLSTATE HY009 (Invalid use of null pointer). If SQL_FALSE, the string arguments of catalog functions are not treated as identifiers. The case is significant. They can either contain a string search pattern or not, depending on the argument. The default value is SQL_FALSE. The *TableType* argument of **SQLTables**, which takes a list of values, is not affected by this attribute. SQL_ATTR_METADATA_ID can also be set on the connection level. (It and SQL_ATTR_ASYNC_ENABLE are the only statement attributes that are also connection attributes.) For more information, see [Arguments in Catalog Functions](arguments-in-catalog-functions).

From the **SQLSetConnectAttr** page:

> **SQL_ATTR_METADATA_ID (ODBC 3.0)** | An SQLUINTEGER value that determines how the string arguments of catalog functions are treated. If SQL_TRUE, the string argument of catalog functions are treated as identifiers. The case is not significant. For nondelimited strings, the driver removes any trailing spaces and the string is folded to uppercase. For delimited strings, the driver removes any leading or trailing spaces and takes literally whatever is between the delimiters. If one of these arguments is set to a null pointer, the function returns SQL_ERROR and SQLSTATE HY009 (Invalid use of null pointer). If SQL_FALSE, the string arguments of catalog functions are not treated as identifiers. The case is significant. They can either contain a string search pattern or not, depending on the argument. The default value is SQL_FALSE. The *TableType* argument of **SQLTables**, which takes a list of values, is not affected by this attribute. SQL_ATTR_METADATA_ID can also be set on the statement level. (It is the only connection attribute that is also a statement attribute.) For more information, see Arguments in Catalog Functions.

Both pages also state:

> ODBC 3.x statement attributes cannot be set at the connection level, with the exception of the SQL_ATTR_METADATA_ID and SQL_ATTR_ASYNC_ENABLE attributes, which are both connection attributes and statement attributes and can be set at either the connection level or the statement level.

**Precedence wording.** Those are the reference's complete statements about the two
scopes: the attribute "can also be set on the connection level" (statement page),
"can also be set on the statement level" (connection page), and "can be set at
either the connection level or the statement level". The reference states **no
precedence or inheritance sentence**. The flex rule (planned by the architect,
reference-silent) is in "SQL_ATTR_METADATA_ID semantics" below. The `HY024` row
above is the discrete-value rule ("the driver must verify the value specified in
*ValuePtr*"); the `HYC00` row no longer applies because the attribute is
supported.

From **Arguments in Catalog Functions** (fetched 2026-12-23):

> Most string arguments can be of one of two different types, depending on the
> value of the SQL_ATTR_METADATA_ID statement attribute.

| Function | Arguments | Type when `SQL_ATTR_METADATA_ID` is SQL_FALSE | Type when `SQL_ATTR_METADATA_ID` is SQL_TRUE |
|---|---|---|---|
| SQLColumnPrivileges | CatalogName, SchemaName, TableName, ColumnName | Ordinary argument, Ordinary argument, Ordinary argument, Pattern value argument | Identifier argument, Identifier argument, Identifier argument, Identifier argument |
| SQLColumns | CatalogName, SchemaName, TableName, ColumnName | Ordinary argument, Pattern value argument, Pattern value argument, Pattern value argument | Identifier argument (all four) |
| SQLForeignKeys | PKCatalogName, PKSchemaName, PKTableName, FKCatalogName, FKSchemaName, FKTableName | Ordinary argument (all six) | Identifier argument (all six) |
| SQLPrimaryKeys | CatalogName, SchemaName, TableName | Ordinary argument (all three) | Identifier argument (all three) |
| SQLProcedureColumns | CatalogName, SchemaName, ProcName, ColumnName | Ordinary argument, Pattern value argument, Pattern value argument, Pattern value argument | Identifier argument (all four) |
| SQLProcedures | CatalogName, SchemaName, ProcName | Ordinary argument, Pattern value argument, Pattern value argument | Identifier argument (all three) |
| SQLSpecialColumns | CatalogName, SchemaName, TableName | Ordinary argument (all three) | Identifier argument (all three) |
| SQLStatistics | CatalogName, SchemaName, TableName | Ordinary argument (all three) | Identifier argument (all three) |
| SQLTablePrivileges | CatalogName, SchemaName, TableName | Ordinary argument, Pattern value argument, Pattern value argument | Identifier argument (all three) |
| SQLTables | CatalogName, SchemaName, TableName, TableType | Pattern value argument, Pattern value argument, Pattern value argument, Value list argument | Identifier argument, Identifier argument, Identifier argument, Value list argument |

From **Identifier Arguments**:

> If a string in an identifier argument is quoted, the driver removes leading
> and trailing blanks and treats literally the string within the quotation
> marks. If the string is not quoted, the driver removes trailing blanks and
> folds the string to uppercase.
>
> Setting an identifier argument to a null pointer returns SQL_ERROR and
> SQLSTATE HY009 (Invalid use of null pointer), unless the argument is a catalog
> name and catalogs are not supported.
>
> These arguments are treated as identifier arguments if the SQL_ATTR_METADATA_ID
> statement attribute is set to SQL_TRUE. In this case, the underscore (_) and
> the percent sign (%) will be treated as the actual character, not as a search
> pattern character. These arguments are treated as either an ordinary argument
> or a pattern argument, depending on the argument, if this attribute is set to
> SQL_FALSE.

From **Pattern Value Arguments**:

> These arguments accept search patterns if the SQL_ATTR_METADATA_ID statement
> attribute is set to SQL_FALSE; they are identifier arguments that do not accept
> a search pattern if this attribute is set to SQL_TRUE.
>
> Passing a null pointer to a search pattern argument does not constrain the
> search for that argument; that is, a null pointer and the search pattern %
> (any characters) are equivalent. However, a zero-length search pattern - that
> is, a valid pointer to a string of length zero - matches only the empty string
> ("").

From **Ordinary Arguments**:

> When a catalog function string argument is an ordinary argument, it is treated
> as a literal string. An ordinary argument accepts neither a string search
> pattern nor a list of values. The case of an ordinary argument is significant,
> and quote characters in the string are taken literally. These arguments are
> treated as ordinary arguments if the SQL_ATTR_METADATA_ID statement attribute
> is set to SQL_FALSE; they are treated as identifier arguments instead if this
> attribute is set to SQL_TRUE. If an ordinary argument is set to a null pointer
> and the argument is a required argument, the function returns SQL_ERROR and
> SQLSTATE HY009 (Invalid use of null pointer). If an ordinary argument is set
> to a null pointer and the argument is not a required argument, the argument's
> behavior is driver-dependent.

Required ordinary arguments: `SQLColumnPrivileges.TableName`,
`SQLForeignKeys.PKTableName` and `FKTableName`, `SQLPrimaryKeys.TableName`,
`SQLSpecialColumns.TableName`, `SQLStatistics.TableName`.

From **Value List Arguments**:

> There is only one value list argument in the ODBC catalog functions: the
> *TableType* argument in **SQLTables**. Setting *TableType* to a null pointer
> is the same as if it is set to SQL_ALL_TABLE_TYPES, which enumerates all
> possible members of the value list. This argument is not affected by the
> SQL_ATTR_METADATA_ID statement attribute.

From the **SQLTables** comments (the enumeration special semantics):

> To support enumeration of catalogs, schemas, and table types, the following
> special semantics are defined for the *CatalogName*, *SchemaName*,
> *TableName*, and *TableType* arguments of **SQLTables**:
>
> - If *CatalogName* is SQL_ALL_CATALOGS and *SchemaName* and *TableName* are
>   empty strings, the result set contains a list of valid catalogs for the data
>   source. (All columns except the TABLE_CAT column contain NULLs.)
> - If *SchemaName* is SQL_ALL_SCHEMAS and *CatalogName* and *TableName* are
>   empty strings, the result set contains a list of valid schemas for the data
>   source. (All columns except the TABLE_SCHEM column contain NULLs.)
> - If *TableType* is SQL_ALL_TABLE_TYPES and *CatalogName*, *SchemaName*, and
>   *TableName* are empty strings, the result set contains a list of valid table
>   types for the data source. (All columns except the TABLE_TYPE column contain
>   NULLs.)

The ten catalog pages' `HY009` rows all have the same shape: a null pointer
for an identifier argument when `SQL_ATTR_METADATA_ID` is set to `SQL_TRUE`
(`CatalogName` only when `SQL_CATALOG_NAME` returns that catalog names are
supported; flex's `SQL_CATALOG_NAME` returns `"Y"`), plus each function's
required-argument clause (the required table names above; `SQLForeignKeys` also
lists both `PKTableName` and `FKTableName` null). `SQLForeignKeys` additionally
keeps its mode selector under `SQL_FALSE`: a null `PKTableName` lists foreign
keys of the named FK table, a null `FKTableName` lists primary keys of the named
PK table, and both null is `HY009`; under `SQL_TRUE` a null in either table name
is `HY009` like every other identifier argument.

The parameter-array and bookmark-pointer attributes (`SQL_ATTR_FETCH_BOOKMARK_PTR`,
`SQL_ATTR_PARAM_BIND_OFFSET_PTR`, `SQL_ATTR_PARAM_BIND_TYPE`,
`SQL_ATTR_PARAM_OPERATION_PTR`, `SQL_ATTR_PARAM_STATUS_PTR`,
`SQL_ATTR_PARAMS_PROCESSED_PTR`, `SQL_ATTR_PARAMSET_SIZE`,
`SQL_ATTR_ROW_OPERATION_PTR`) are valid ODBC 3.0 statement attributes the
driver does not implement; the reference's HYC00 row is the governing rule.

### SQLGetStmtAttr

#### Returns

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE

When **SQLGetStmtAttr** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLGetStmtAttr** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | The data returned in *\*ValuePtr* was truncated to be *BufferLength* minus the length of a null-termination character. The length of the untruncated string value is returned in \**StringLengthPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 24000 | Invalid cursor state | The argument *Attribute* was SQL_ATTR_ROW_NUMBER and the cursor was not open, or the cursor was positioned before the start of the result set or after the end of the result set. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the argument *MessageText* describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLGetStmtAttr** function was called. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | *(DM) \*ValuePtr* is a character string, and BufferLength was less than zero, but not equal to SQL_NTS. |
| HY092 | Invalid attribute/option identifier | The value specified for the argument *Attribute* was not valid for the version of ODBC supported by the driver. |
| HY109 | Invalid cursor position | The *Attribute* argument was SQL_ATTR_ROW_NUMBER and the row had been deleted or could not be fetched. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC statement attribute for the version of ODBC supported by the driver, but was not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver corresponding to the *StatementHandle* does not support the function. |

#### Applicable argument rules

- "If the value is a SQLULEN value, some drivers may only write the lower
  32-bit or 16-bit of a buffer and leave the higher-order bit unchanged.
  Therefore, applications should use a buffer of SQLULEN and initialize the
  value to 0 before calling this function. Also, the *BufferLength* and
  *StringLengthPtr* arguments are not used."
- The read-only attributes are `SQL_ATTR_IMP_PARAM_DESC`,
  `SQL_ATTR_IMP_ROW_DESC`, and `SQL_ATTR_ROW_NUMBER`.

### Explicit application-descriptor assignment (verbatim)

From the SQLSetStmtAttr page:

**Returns**

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

**SQLSTATE rows**

> | HY017 | Invalid use of an automatically allocated descriptor handle | (DM) The *Attribute* argument was SQL_ATTR_IMP_ROW_DESC or SQL_ATTR_IMP_PARAM_DESC. (DM) The *Attribute* argument was SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC, and the value in *ValuePtr* was an implicitly allocated descriptor handle other than the handle originally allocated for the ARD or APD. |
>
> | HY024 | Invalid attribute value | Given the specified *Attribute* value, an invalid value was specified in *ValuePtr*. (The Driver Manager returns this SQLSTATE only for connection and statement attributes that accept a discrete set of values, such as SQL_ATTR_ACCESS_MODE or SQL_ATTR_ASYNC_ENABLE. For all other connection and statement attributes, the driver must verify the value specified in *ValuePtr*.) The *Attribute* argument was SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC, and *ValuePtr* was an explicitly allocated descriptor handle that is not on the same connection as the *StatementHandle* argument. |

**Descriptor attribute rows**

> | SQL_ATTR_APP_PARAM_DESC (ODBC 3.0) | The handle to the APD for subsequent calls to **SQLExecute** and **SQLExecDirect** on the statement handle. The initial value of this attribute is the descriptor implicitly allocated when the statement was initially allocated. If the value of this attribute is set to SQL_NULL_DESC or the handle originally allocated for the descriptor, an explicitly allocated APD handle that was previously associated with the statement handle is dissociated from it and the statement handle reverts to the implicitly allocated APD handle. This attribute cannot be set to a descriptor handle that was implicitly allocated for another statement or to another descriptor handle that was implicitly set on the same statement; implicitly allocated descriptor handles cannot be associated with more than one statement or descriptor handle. |
>
> | SQL_ATTR_APP_ROW_DESC (ODBC 3.0) | The handle to the ARD for subsequent fetches on the statement handle. The initial value of this attribute is the descriptor implicitly allocated when the statement was initially allocated. If the value of this attribute is set to SQL_NULL_DESC or the handle originally allocated for the descriptor, an explicitly allocated ARD handle that was previously associated with the statement handle is dissociated from it and the statement handle reverts to the implicitly allocated ARD handle. This attribute cannot be set to a descriptor handle that was implicitly allocated for another statement or to another descriptor handle that was implicitly set on the same statement; implicitly allocated descriptor handles cannot be associated with more than one statement or descriptor handle. |
>
> | SQL_ATTR_IMP_PARAM_DESC (ODBC 3.0) | The handle to the IPD. The value of this attribute is the descriptor allocated when the statement was initially allocated. The application cannot set this attribute. This attribute can be retrieved by a call to **SQLGetStmtAttr** but not set by a call to **SQLSetStmtAttr**. |
>
> | SQL_ATTR_IMP_ROW_DESC (ODBC 3.0) | The handle to the IRD. The value of this attribute is the descriptor allocated when the statement was initially allocated. The application cannot set this attribute. This attribute can be retrieved by a call to **SQLGetStmtAttr** but not set by a call to **SQLSetStmtAttr**. |

**Comments (dissociation and routing)**

> Calling **SQLSetStmtAttr** for one statement can affect other statements. This occurs when the APD or ARD associated with the statement is explicitly allocated and is also associated with other statements. Because **SQLSetStmtAttr** modifies the APD or ARD, the modifications apply to all statements with which this descriptor is associated. If this is not the required behavior, the application should dissociate this descriptor from the other statements (by calling **SQLSetStmtAttr** to set the SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC field to a different descriptor handle) before calling **SQLSetStmtAttr** again.
>
> When a descriptor field is set as a result of the corresponding statement attribute being set, the field is set only for the applicable descriptors that are currently associated with the statement identified by the *StatementHandle* argument, and the attribute setting does not affect any descriptors that may be associated with that statement in the future. When a descriptor field that is also a statement attribute is set by a call to **SQLSetDescField**, the corresponding statement attribute is set. If an explicitly allocated descriptor is dissociated from a statement, a statement attribute that corresponds to a header field will revert to the value of the field in the implicitly allocated descriptor.
>
> When a statement is allocated (see **SQLAllocHandle**), four descriptor handles are automatically allocated and associated with the statement. Explicitly allocated descriptor handles can be associated with the statement by calling **SQLAllocHandle** with an *fHandleType* of SQL_HANDLE_DESC to allocate a descriptor handle and then calling **SQLSetStmtAttr** to associate the descriptor handle with the statement.

From the SQLFreeHandle page:

**Returns**

> SQL_SUCCESS, SQL_ERROR, or SQL_INVALID_HANDLE.
>
> If **SQLFreeHandle** returns SQL_ERROR, the handle is still valid.

**SQLSTATE row**

> | HY017 | Invalid use of an automatically allocated descriptor handle. | (DM) The *Handle* argument was set to the handle for an automatically allocated descriptor. |

**Freeing a Descriptor Handle**

> A call to **SQLFreeHandle** with a *HandleType* of SQL_HANDLE_DESC frees the descriptor handle in *Handle*. The call to **SQLFreeHandle** does not release any memory allocated by the application that may be referenced by a pointer field (including SQL_DESC_DATA_PTR, SQL_DESC_INDICATOR_PTR, and SQL_DESC_OCTET_LENGTH_PTR) of any descriptor record of *Handle*. The memory allocated by the driver for fields that are not pointer fields is freed when the handle is freed. When a user-allocated descriptor handle is freed, all statements that the freed handle had been associated with revert to their respective automatically allocated descriptor handles.
>
> Notice that **SQLDisconnect** automatically drops any statements and descriptors open on the connection.

From the SQLGetStmtAttr page:

**Returns**

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

**Read-only attributes**

> The following statement attributes are read-only, so can be retrieved by **SQLGetStmtAttr**, but not set by **SQLSetStmtAttr**:
>
> - SQL_ATTR_IMP_PARAM_DESC
> - SQL_ATTR_IMP_ROW_DESC
> - SQL_ATTR_ROW_NUMBER

### SQL_ATTR_MAX_LENGTH and SQL_ATTR_ASYNC_ENABLE (verbatim)

From the SQLSetStmtAttr page:

**Returns**

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

**SQLSTATE rows**

> | 01S02 | Option value changed | The driver did not support the value specified in *ValuePtr*, or the value specified in *ValuePtr* was invalid because of implementation working conditions, so the driver substituted a similar value. (**SQLGetStmtAttr** can be called to determine the temporarily substituted value.) The substitute value is valid for the *StatementHandle* until the cursor is closed, at which point the statement attribute reverts to its previous value. The statement attributes that can be changed are: SQL_ATTR_CONCURRENCY SQL_ATTR_CURSOR_TYPE SQL_ATTR_KEYSET_SIZE SQL_ATTR_MAX_LENGTH SQL_ATTR_MAX_ROWS SQL_ATTR_QUERY_TIMEOUT SQL_ATTR_ROW_ARRAY_SIZE SQL_ATTR_SIMULATE_CURSOR (Function returns SQL_SUCCESS_WITH_INFO.) |
>
> | HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLSetStmtAttr** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
>
> | HY024 | Invalid attribute value | Given the specified *Attribute* value, an invalid value was specified in *ValuePtr*. (The Driver Manager returns this SQLSTATE only for connection and statement attributes that accept a discrete set of values, such as SQL_ATTR_ACCESS_MODE or SQL_ATTR_ASYNC_ENABLE. For all other connection and statement attributes, the driver must verify the value specified in *ValuePtr*.) The *Attribute* argument was SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC, and *ValuePtr* was an explicitly allocated descriptor handle that is not on the same connection as the *StatementHandle* argument. |
>
> | HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC statement attribute for the version of ODBC supported by the driver but was not supported by the driver. The *Attribute* argument was SQL_ATTR_ASYNC_ENABLE, and a call to **SQLGetInfo** with an *InfoType* of SQL_ASYNC_MODE returns SQL_AM_CONNECTION. The *Attribute* argument was SQL_ATTR_ENABLE_AUTO_IPD, and the value of the connection attribute SQL_ATTR_AUTO_IPD was SQL_FALSE. |

**Attribute rows**

> | SQL_ATTR_ASYNC_ENABLE (ODBC 1.0) | A SQLULEN value that specifies whether a function called with the specified statement is executed asynchronously: SQL_ASYNC_ENABLE_OFF = Disable statement level asynchronous execution support (the default). SQL_ASYNC_ENABLE_ON = Enable statement level asynchronous execution support. For more information, see [Asynchronous Execution (Polling Method)](../develop-app/asynchronous-execution-polling-method). For drivers with statement level asynchronous execution support, the statement attribute SQL_ATTR_ASYNC_ENABLE is read only. Its value is the same as the value of the connection level attribute with the same name at the time the statement handle was allocated. Calling **SQLSetStmtAttr** to set SQL_ATTR_ASYNC_ENABLE when the SQL_ASYNC_MODE *InfoType* returns SQL_AM_CONNECTION returns SQLSTATE HYC00 (Optional feature not implemented). For more information, see [SQLSetConnectAttr Function](sqlsetconnectattr-function) for more information. |
>
> | SQL_ATTR_MAX_LENGTH (ODBC 1.0) | An SQLULEN value that specifies the maximum amount of data that the driver returns from a character or binary column. If *ValuePtr* is less than the length of the available data, **SQLFetch** or **SQLGetData** truncates the data and returns SQL_SUCCESS. If *ValuePtr* is 0 (the default), the driver attempts to return all available data. If the specified length is less than the minimum amount of data that the data source can return or greater than the maximum amount of data that the data source can return, the driver substitutes that value and returns SQLSTATE 01S02 (Option value changed). The value of this attribute can be set on an open cursor; however, the setting might not take effect immediately, in which case the driver will return SQLSTATE 01S02 (Option value changed) and reset the attribute to its original value. This attribute is intended to reduce network traffic and should be supported only when the data source (as opposed to the driver) in a multiple-tier driver can implement it. This mechanism should not be used by applications to truncate data; to truncate data received, an application should specify the maximum buffer length in the *BufferLength* argument in **SQLBindCol** or **SQLGetData**. |

**Comments (attribute scope)**

> The ability to set statement attributes at the connection level by calling **SQLSetConnectAttr** has been deprecated in ODBC *3.x*. ODBC *3.x* applications should never set statement attributes at the connection level. ODBC *3.x* statement attributes cannot be set at the connection level, with the exception of the SQL_ATTR_METADATA_ID and SQL_ATTR_ASYNC_ENABLE attributes, which are both connection attributes and statement attributes, and can be set at either the connection level or the statement level.

From the SQLGetStmtAttr page:

**Comments (integer output width)**

> A call to **SQLGetStmtAttr** returns in *\*ValuePtr* the value of the statement attribute specified in *Attribute*. That value can either be a SQLULEN value or a null-terminated character string. If the value is a SQLULEN value, some drivers may only write the lower 32-bit or 16-bit of a buffer and leave the higher-order bit unchanged. Therefore, applications should use a buffer of SQLULEN and initialize the value to 0 before calling this function. Also, the *BufferLength* and *StringLengthPtr* arguments are not used.

From the SQLSetConnectAttr page:

**Returns**

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_INVALID_HANDLE, or SQL_STILL_EXECUTING.

**Attribute row**

> | SQL_ATTR_ASYNC_ENABLE (ODBC 3.0) | A SQLULEN value that specifies whether a function called with a statement on the specified connection is executed asynchronously: SQL_ASYNC_ENABLE_OFF = Disable connection level asynchronous execution support for statement operations (the default). SQL_ASYNC_ENABLE_ON = Enable connection level asynchronous execution support for statement operations. This attribute can be set whether **SQLGetInfo** with the SQL_ASYNC_MODE information type returns SQL_AM_CONNECTION or SQL_AM_STATEMENT. |

**Set before or after connection**

> | SQL_ATTR_ASYNC_ENABLE | Either[2] |
>
> [2] SQL_ATTR_ASYNC_ENABLE must be set before there is an active statement.

From the SQLGetData page:

**Retrieving Data with SQLGetData (verbatim steps)**

> 3. If the SQL_ATTR_MAX_LENGTH statement attribute is set to a nonzero value, if the column contains character or binary data, and if **SQLGetData** has not previously been called for the column, the data is truncated to SQL_ATTR_MAX_LENGTH bytes.
>
> 4. Converts the data to the type specified in *TargetType*. The data is given the default precision and scale for that data type. ...
>
> 5. If the data was converted to a variable-length data type, such as character or binary, **SQLGetData** checks whether the length of the data exceeds *BufferLength*. If the length of character data (including the null-termination character) exceeds *BufferLength*, **SQLGetData** truncates the data to *BufferLength* less the length of a null-termination character. It then null-terminates the data. If the length of binary data exceeds the length of the data buffer, **SQLGetData** truncates it to *BufferLength* bytes.
>
>    If the data buffer supplied is too small to hold the null-termination character, **SQLGetData** returns SQL_SUCCESS_WITH_INFO and SQLSTATE 01004.
>
>    **SQLGetData** never truncates data converted to fixed-length data types; it always assumes that the length of *\*TargetValuePtr* is the size of the data type.
>
> 7. Places the length of the data in *\*StrLen_or_IndPtr*. If *StrLen_or_IndPtr* was a null pointer, **SQLGetData** does not return the length.
>
>    - For character or binary data, this is the length of the data after conversion and before truncation due to *BufferLength*. If the driver cannot determine the length of the data after conversion, as is sometimes the case with long data, it returns SQL_SUCCESS_WITH_INFO and sets the length to SQL_NO_TOTAL. (The last call to **SQLGetData** must always return the length of the data, not zero or SQL_NO_TOTAL.) If data was truncated due to the SQL_ATTR_MAX_LENGTH statement attribute, the value of this attribute - as opposed to the actual length - is placed in *\*StrLen_or_IndPtr*. This is because this attribute is designed to truncate data on the server before conversion, so the driver has no way of figuring out what the actual length is. When **SQLGetData** is called multiple times in succession for the same column, this is the length of the data available at the start of the current call; that is, the length decreases with each subsequent call.
>    - For all other data types, this is the length of the data after conversion; that is, it is the size of the type to which the data was converted.
>
> 8. If the data is truncated without loss of significance during conversion (for example, the real number 1.234 is truncated when converted to the integer 1) or because *BufferLength* is too small (for example, the string "abcdef" is placed in a 4-byte buffer), **SQLGetData** returns SQLSTATE 01004 (Data truncated) and SQL_SUCCESS_WITH_INFO. If data is truncated without loss of significance due to the SQL_ATTR_MAX_LENGTH statement attribute, **SQLGetData** returns SQL_SUCCESS and does not return SQLSTATE 01004 (Data truncated).

From the SQLFetch page:

**Returning Data in Bound Columns (verbatim steps)**

> 2. If the SQL_ATTR_MAX_LENGTH statement attribute is set to a nonzero value and the column contains character or binary data, the data is truncated to SQL_ATTR_MAX_LENGTH bytes.
>
> 4. If the data was converted to a variable-length data type, such as character or binary, **SQLFetch** checks whether the length of the data exceeds the length of the data buffer. If the length of character data (including the null-termination character) exceeds the length of the data buffer, **SQLFetch** truncates the data to the length of the data buffer less the length of a null-termination character. It then null-terminates the data. If the length of binary data exceeds the length of the data buffer, **SQLFetch** truncates it to the length of the data buffer. The length of the data buffer is specified with *BufferLength* in **SQLBindCol**.
>
> 6. Puts the length of the data in the length/indicator buffer. ... For character or binary data, this is the length of the data after conversion and before truncation because of the data buffer being too small. ... If data was truncated because of the SQL_ATTR_MAX_LENGTH statement attribute, the value of this attribute is put in the length/indicator buffer instead of the actual length. This is because this attribute is designed to truncate data on the server before conversion, so that the driver has no way of figuring out what the actual length is. ... For all other data types, this is the length of the data after conversion; that is, it is the size of the type to which the data was converted.
>
> 7. If the data is truncated during conversion without a loss of significant digits (for example, the real number 1.234 is truncated to the integer 1 when converted), **SQLFetch** returns SQLSTATE 01S07 (Fractional truncation) and SQL_SUCCESS_WITH_INFO. If the data is truncated because the length of the data buffer is too small (for example, the string "abcdef" is put in a 4-byte buffer), **SQLFetch** returns SQLSTATE 01004 (Data truncated) and SQL_SUCCESS_WITH_INFO. If data is truncated because of the SQL_ATTR_MAX_LENGTH statement attribute, **SQLFetch** returns SQL_SUCCESS and does not return SQLSTATE 01S07 (Fractional truncation) or SQLSTATE 01004 (Data truncated). If data is truncated during conversion with a loss of significant digits (for example, if an SQL_INTEGER value greater than 100,000 were converted to an SQL_C_TINYINT), **SQLFetch** returns SQLSTATE 22003 (Numeric value out of range) and SQL_ERROR (if the rowset size is 1) or SQL_SUCCESS_WITH_INFO (if the rowset size is greater than 1).

From the SQLGetInfo page:

**Returns**

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

**SQLSTATE rows**

> | HY096 | Information type out of range | The value specified for the argument *InfoType* was not valid for the version of ODBC supported by the driver. |
>
> | HYC00 | Optional field not implemented | The value specified for the argument *InfoType* was a driver-specific value that is not supported by the driver. |

**SQL_ASYNC_MODE row**

> | SQL_ASYNC_MODE | 3.0 | A SQLUINTEGER value that indicates the level of asynchronous support in the driver:SQL_AM_CONNECTION = Connection level asynchronous execution is supported. Either all statement handles associated with a given connection handle are in asynchronous mode or all are in synchronous mode. A statement handle on a connection cannot be in asynchronous mode while another statement handle on the same connection is in synchronous mode, and vice versa.SQL_AM_STATEMENT = Statement level asynchronous execution is supported. Some statement handles associated with a connection handle can be in asynchronous mode, while other statement handles on the same connection are in synchronous mode.SQL_AM_NONE = Asynchronous mode is not supported. |

From the Asynchronous Execution (Polling Method) page:

**Verbatim rules**

> Whether a function executes synchronously or asynchronously is driver specific. ...
>
> While a function is executing asynchronously, the application can call functions on any other statements. The application can also call functions on any connection, except the one associated with the asynchronous statement. But the application can only call the original function and the following functions (with the statement handle or its associated connection, environment handle), after a statement operation returns SQL_STILL_EXECUTING:
>
> - SQLCancel
> - SQLCancelHandle (on the statement handle)
> - SQLGetDiagField
> - SQLGetDiagRec
> - SQLAllocHandle
> - SQLGetEnvAttr
> - SQLGetConnectAttr
> - SQLDataSources
> - SQLDrivers
> - SQLGetInfo
> - SQLGetFunctions
> - SQLNativeSql
>
> If the application calls any other function with the asynchronous statement or with the connection associated with that statement, the function returns SQLSTATE HY010 (Function sequence error), for example. ...
>
> When an application calls a function to determine whether it is still executing asynchronously, it must use the original statement handle. This is because asynchronous execution is tracked on a per-statement basis. The application must also supply valid values for the other arguments - the original arguments will do - to get past error checking in the Driver Manager. However, after the driver checks the statement handle and determines that the statement is executing asynchronously, it ignores all other arguments.
>
> While a function is executing asynchronously - that is, after it has returned SQL_STILL_EXECUTING and before it returns a different code - the application can cancel it by calling **SQLCancel** or **SQLCancelHandle** with the same statement handle. ... To determine whether the function was canceled, the application calls the function again. If the function was canceled, it returns SQL_ERROR and SQLSTATE HY008 (Operation canceled). ...
>
> The application should process diagnostic records in the repeating loop of the original function. If **SQLGetDiagField** or **SQLGetDiagRec** is called when an asynchronous function is executing, it will return the current list of diagnostic records. Each time the original function call is repeated, it clears previous diagnostic records.
>
> Asynchronous execution is supported for most functions that are largely executed on the data source, such as the functions to establish connections, prepare and execute SQL statements, retrieve metadata, fetch data, and commit transactions. ...
>
> The following code demonstrates how the polling model works:
>
> ```
> while ((rc=SQLExecDirect(hstmt1,"SELECT * FROM Orders",SQL_NTS))==SQL_STILL_EXECUTING) {
>    // While the statement is still executing, do something else.
>    // Do not use hstmt1, because it is being used asynchronously.
> }
> ```
>
> The application should process diagnostic records in the repeating loop of the original function.

The page's own example also marks `SQLExecDirect(hstmt2, ...)` (a second statement on the same connection) and `SQLGetInfo(hdbc1, ...)` as HY010 while `hstmt1` executes asynchronously, and `SQLGetInfo(hdbc2, ...)`/`SQLTables(hstmt3, ...)` on other connections as OK. The prose above says other statements and connections are usable except the statement's connection; the code example's `hstmt2`-on-`hdbc1` line differs from that prose. Flex follows the architect's per-connection gate (see "Asynchronous execution semantics"): operations on the in-flight statement or its connection are HY010 except the reference's allowed list, the original function, and `SQLCompleteAsync`.

From the SQLCompleteAsync page:

**Syntax**

> ```
> SQLRETURN SQLCompleteAsync(
>    SQLSMALLINT HandleType,
>    SQLHANDLE   Handle,
>    RETCODE *   AsyncRetCodePtr);
> ```

**Arguments**

> *HandleType* [Input] The type of the handle on which to complete asynchronous processing. Valid values are SQL_HANDLE_DBC or SQL_HANDLE_STMT.
>
> *Handle* [Input] The handle on which to complete asynchronous processing. If *Handle* is not a valid handle of the type specified by *HandleType*, **SQLCompleteAsync** returns SQL_INVALID_HANDLE.
>
> *AsyncRetCodePtr* [Output] Pointer to a buffer that will contain the return code of the asynchronous API. If *AsyncRetCodePtr* is NULL, **SQLCompleteAsync** returns SQL_ERROR.

**Returns**

> SQL_SUCCESS, SQL_ERROR, SQL_NO_DATA, or SQL_INVALID_HANDLE.

**Diagnostics**

> If **SQLCompleteAsync** returns SQL_SUCCESS, an application should get the return code of the asynchronous function from the buffer pointed to by *AsyncRetCodePtr*. The associated SQLSTATE, if any, can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL_HANDLE_STMT and a statement handle or a *HandleType* of SQL_HANDLE_DBC and a connection handle. Those diagnostic records are associated with the asynchronous function, not this **SQLCompleteAsync** function.
>
> **SQLCompleteAsync** returns a code other than SQL_SUCCESS to indicate that **SQLCompleteAsync** is not called correctly. **SQLCompleteAsync** will not post any diagnostic record in this case. Possible return codes are:
>
> - SQL_INVALID_HANDLE: The handle indicated by *HandleType* and *Handle* is not a valid handle.
> - SQL_ERROR: *AsyncRetCodePtr* is NULL or asynchronous processing is not enabled on the handle.
> - SQL_NO_DATA: In notification mode, an asynchronous operation is not in progress or the Driver Manager has not notified the application. In polling mode, an asynchronous operation is not in progress.

**Comments**

> In polling based asynchronous processing mode, *AsyncRetCodePtr* might be SQL_STILL_EXECUTING when **SQLCompleteAsync** returns SQL_SUCCESS. Application should keep polling until *AsyncRetCodePtr* is not SQL_STILL_EXECUTING. In notification based asynchronous processing mode, *AsyncRetCodePtr* will never be SQL_STILL_EXECUTING.

> **SQLCompleteAsync** is only implemented in the ODBC Driver Manager.

**Conformance** Version Introduced: ODBC 3.8 Standards Compliance: None.

## Scope of this slice (ADR 0012)

The statement attribute surface is split by
[ADR 0012](../../adr/0012-attribute-passthrough.md). The host keeps the attributes
its own machinery needs (decision 2), answers them locally, and sends no
sidecar frame for them. Every other statement attribute is forwarded to the
sidecar by its raw ODBC `SQL_ATTR_*` identifier and value (decision 3); the
sidecar owns validation, storage, substitution, and readback. Behavior is
preserved: the same return codes and SQLSTATEs come back, now from the sidecar
policy for the forwarded set. The host never pre-checks a forwarded value; a
sidecar rejection is mapped from the reply (decision 5).

No new SQL Server capture is added. This is a host/sidecar contract change, not
a server behavior: the attribute values are driver-defined, so the capture is
not an oracle, and the reference is explicit for the states below. The existing
explicit-application-descriptor captures stay unchanged because those
attributes remain host-owned.

**`SQL_ATTR_MAX_LENGTH` and asynchronous execution (phase 5 merged slice).**
Two attributes move from the forwarded set to host-owned (ADR 0012 decision 2):
`SQL_ATTR_MAX_LENGTH` (id 3) is stored by the host and honored by `SQLGetData`
and `SQLFetch` bound-column conversion; `SQL_ATTR_ASYNC_ENABLE` (id 4) is stored
by the host at statement and connection scope and drives statement-level
asynchronous execution (`SQL_ASYNC_MODE` = `SQL_AM_STATEMENT`), with the new
`SQLCompleteAsync` entrypoint. Neither value crosses the wire as
`SetAttributeRequest`/`GetAttributeRequest`, and no proto, sidecar, or
SQL Server capture changes for them. Async execution is host-local and maps
polling onto the existing sidecar round trips without server streaming; the
design is recorded in ADR 0002 §8 as amended (2026-12-24), with the accompanying
grill notes in
`docs/adr/grill-notes/0002-ipc-concurrency-cancellation-grill-notes.md` (see "Asynchronous
execution semantics").

**`SQL_ATTR_METADATA_ID` (phase 5).** The attribute is a forwarded attribute in
ADR 0012 decision 3 and is now supported at both statement and connection scope
by the sidecar store. The host keeps no metadata policy: it forwards the raw id
and value for set/get, and forwards catalog filters verbatim as before. No proto
change is needed: every catalog request already carries `connection_id` and
`statement_id` and the attribute messages already carry `scope`,
`connection_id`, `statement_id`, and the raw value. The sidecar resolves the
effective value for each catalog call and applies the identifier rules (see
"SQL_ATTR_METADATA_ID semantics"). No SQL Server capture is added: the baseline
never sets the attribute (`SQL_FALSE` default), so every captured catalog
scenario keeps its current pattern/ordinary behavior and stays green. The mock
and the Java sample are the full backends that implement this contract; the
reduced Rust and C# starters keep their `HYC00` gap for forwarded attributes and
catalog calls (ADR 0015).

### Host-owned statement attributes (ADR 0012 decision 2)

The host answers these locally and sends no frame. Identifiers are the
`sdk/src/odbc/mod.rs` constants.

| Attribute (id) | Why the host owns it |
|---|---|
| `SQL_ATTR_MAX_ROWS` (1) | The host trims result pages to this limit. It tracks the requested value and the effective limit the open cursor was installed with: a set while the cursor is open reports `01S02`, a get reports the effective limit, and closing the cursor restores the requested value for the next execute. |
| `SQL_ATTR_KEYSET_SIZE` (8) | The host-local cursor close restores the requested value after the `01S02` substitute, which a sidecar cannot observe; the host stores the request, applies the substituted 0 while the cursor is open, and restores it on close (ADR 0012 decision 2). |
| `SQL_ATTR_QUERY_TIMEOUT` (0) | The host derives the per-operation deadline from it. |
| `SQL_ATTR_MAX_LENGTH` (3) | The host's `SQLGetData` and `SQLFetch` conversion paths apply the byte cap to character/binary source columns before conversion (reference step order), the host answers any value directly with no data-source bounds, and the value has no sidecar behavior (moved from forwarded; see "SQL_ATTR_MAX_LENGTH semantics"). |
| `SQL_ATTR_ASYNC_ENABLE` (4) | The host schedules the asynchronous worker and publishes the in-flight record; it owns the statement override and connection default, the effective-value inheritance, and the handle/connection gate (moved from forwarded; see "Asynchronous execution semantics"). |
| `SQL_ATTR_RETRIEVE_DATA` (11) | The host's fetch path reads it to suppress bound-column retrieval. |
| `SQL_ATTR_CURSOR_TYPE` (6), `SQL_ATTR_CURSOR_SCROLLABLE` (-1), `SQL_ATTR_CURSOR_SENSITIVITY` (-2), `SQL_ATTR_CONCURRENCY` (7) | The effective value shapes the host's static-snapshot request (ADR 0010 decision 2) and follows the consistency table; a `01S02` substitute is restored to the requested value when the cursor closes, and the sidecar cannot observe a host-local close (`docs/archive/deferred.md`, 2026-12-07). |
| `SQL_ATTR_ROW_BIND_TYPE` (5), `SQL_ATTR_ROW_BIND_OFFSET_PTR` (23), `SQL_ATTR_ROW_ARRAY_SIZE` (27) and `SQL_ROWSET_SIZE` (9), `SQL_ATTR_ROW_STATUS_PTR` (25), `SQL_ATTR_ROWS_FETCHED_PTR` (26) | Real ARD/IRD header state shared with `SQLSetDescField` and consumed by `SQLFetch`. |
| `SQL_ATTR_APP_ROW_DESC` (10010), `SQL_ATTR_APP_PARAM_DESC` (10011), `SQL_ATTR_IMP_ROW_DESC` (10012), `SQL_ATTR_IMP_PARAM_DESC` (10013) | Descriptor handles owned by the host registry. |
| `SQL_ATTR_ROW_NUMBER` (14) | The host's live cursor position. |

The host also keeps the ABI concerns (ADR 0012 decision 2): handle and
connection-state gates, the cursor-open `24000` / prepared `HY011` ordering for
the cursor-shaping family, and each attribute's output width. `USE_BOOKMARKS`
and `SIMULATE_CURSOR` are forwarded, but the host still runs the `24000` /
`HY011` gate for them before forwarding; `CONCURRENCY` and `CURSOR_TYPE` stay
entirely host-owned.

### Forwarded statement attributes (ADR 0012 decision 3)

Sent as `SetAttributeRequest`/`GetAttributeRequest` with the raw identifier and
the raw `ValuePtr` as a zero-extended `integer` (no accepted statement
attribute is character-valued). The sidecar owns the policy below.

| Attribute (id) | Set | Get |
|---|---|---|
| `SQL_ATTR_NOSCAN` (2) | `SQL_NOSCAN_OFF`/`ON` stored; any other value `HY024` | the stored value |
| `SQL_ATTR_USE_BOOKMARKS` (12) | `SQL_UB_OFF` stored; the defined bookmarks-on values `SQL_UB_ON` (1, with the ODBC 2.x alias `SQL_UB_FIXED`, also 1) and `SQL_UB_VARIABLE` (2) are `HYC00`; any undefined value (for example 99) is `HY024` | `SQL_UB_OFF` |
| `SQL_ATTR_ENABLE_AUTO_IPD` (15) | 0 stored; 1 `HYC00`; any other value `HY024` | 0 |
| `SQL_ATTR_METADATA_ID` (10014) | `SQL_FALSE` (0) and `SQL_TRUE` (1) stored as the statement-level override; any other value `HY024` (stored state unchanged) | the effective value: the statement-level value when set, otherwise the connection-level value, otherwise `SQL_FALSE` (0); written at 4 bytes (lower 32 bits of the reference's `SQLULEN` output; its argument rule allows writing only the lower 32 bits) |
| `SQL_ATTR_SIMULATE_CURSOR` (10) | `HYC00` | `HYC00` |
| `SQL_ATTR_FETCH_BOOKMARK_PTR` (16), `SQL_ATTR_PARAM_BIND_OFFSET_PTR` (17), `SQL_ATTR_PARAM_BIND_TYPE` (18), `SQL_ATTR_PARAM_OPERATION_PTR` (19), `SQL_ATTR_PARAM_STATUS_PTR` (20), `SQL_ATTR_PARAMS_PROCESSED_PTR` (21), `SQL_ATTR_PARAMSET_SIZE` (22), `SQL_ATTR_ROW_OPERATION_PTR` (24) | `HYC00` | `HYC00` |
| any other identifier | `HY092` | `HY092` |

The mock and the three samples reproduce this table exactly; the Java sample is
a full backend for `SQL_ATTR_METADATA_ID`, while the reduced Rust and C#
starters return `HYC00` for it as for every forwarded attribute. "The same
errors on get" means the attributes that error on set (`SIMULATE_CURSOR`, the
parameter-array/bookmark-pointer group, and an unknown identifier) return the
same `HYC00`/`HY092` on get; the value attributes (`NOSCAN`, `ENABLE_AUTO_IPD`,
`USE_BOOKMARKS`, `METADATA_ID`) return their stored/default/effective value.
`HY024` is a set-side value check. `SQL_ATTR_KEYSET_SIZE`, `SQL_ATTR_MAX_LENGTH`,
and `SQL_ATTR_ASYNC_ENABLE` are host-owned and are never forwarded (see the
host-owned table above); the mock and samples keep their existing handler
entries for the unreachable raw ids, but the host sends no frame for them.

### Wire contract (ADR 0012)

- Messages: `SetAttributeRequest` and `GetAttributeRequest` carry `scope`
  (connection or statement), `connection_id`, `statement_id` (statement scope
  only; 0 otherwise), and `attribute` as an `int32` raw ODBC `SQL_ATTR_*`.
  `SetAttributeRequest` also carries `value`, a oneof of `integer` (the raw
  `SQLPOINTER`/`SQLULEN`/`SQLUINTEGER` zero-extended), `text` (UTF-8), or
  `null`. `AttributeResponse` carries `success`, `sql_state`,
  `error_message`, `OperationStatus status`, and the same `value` oneof for a
  get reply (decision 1).
- Envelope entries: `set_attribute = 38`, `get_attribute = 39`, response
  `attribute = 16`.
- Status/SQLSTATE mapping (decision 5): `success` with success/unspecified →
  `SQL_SUCCESS`; `SUCCESS_WITH_INFO` → `SQL_SUCCESS_WITH_INFO` with the
  reply's `01S02` diagnostic; `NO_DATA` → `SQL_NO_DATA`; failure →
  `SQL_ERROR` with the reply's SQLSTATE and message; unexpected or malformed
  reply → `SQL_ERROR`/`HY000`; transport failure → `SQL_ERROR`/`08S01` with
  the sidecar shut down.
- Deadline: a statement attribute request uses the statement's
  `SQL_ATTR_QUERY_TIMEOUT` deadline (`None` when 0) (decision 6).
- No capability bit: the envelope stays protocol version 1 and the hello
  exchange is unchanged; a sidecar that does not understand the entry answers
  a protocol/empty-body error, mapped to `HY000` (decision 4).
- The host keeps the ABI concerns in the "Host-owned" section above: the
  `SQL_INVALID_HANDLE` handle/connection-state gate, the `24000`/`HY011`
  cursor-shaping gate, and each attribute's output width.

## SQL_ATTR_METADATA_ID semantics

`SQL_ATTR_METADATA_ID` (id 10014) is a forwarded attribute at both scopes
(ADR 0012 decision 3). The sidecar owns validation, storage, precedence, and
read-back; the host sends the raw id and the application's raw value and does not
pre-check or normalize either attributes or catalog filters. The sidecar reads
the attribute store when it handles a catalog request (the request carries
`connection_id` and `statement_id`).

### Storage, scope, and precedence

- **Values.** `SQL_FALSE` is 0 and `SQL_TRUE` is 1 (`SQL_METADATA_ID_OFF` /
  `SQL_METADATA_ID_ON` in the header; the statement attribute is passed in
  `ValuePtr` as an integer, `StringLength` ignored). Every other value is
  `SQL_ERROR`/`HY024` (the reference's discrete-value rule) and leaves the
  stored state unchanged. The default is `SQL_FALSE` at both scopes.
- **Connection scope.** `SQLSetConnectAttr(METADATA_ID, value)` stores the
  connection value; `SQLGetConnectAttr(METADATA_ID)` returns the stored value
  (default 0). The per-connection store survives `connect`/`disconnect` like
  the other forwarded connection attributes.
- **Statement scope.** `SQLSetStmtAttr(METADATA_ID, value)` stores a
  statement-level override on that statement; `SQLGetStmtAttr(METADATA_ID)`
  returns the **effective** value. A statement that has never had a successful
  statement-level set inherits the connection's value and tracks later
  connection changes; a statement-level set overrides the connection value even
  when the connection is later changed. The statement override is discarded
  when the statement is freed.
- **Effective value.** `effective = statement_value ?? connection_value ??
  SQL_FALSE`. This precedence/inheritance rule is the flex rule chosen by the
  architect: the reference states the dual scope (quoted in the digest) but
  gives no precedence or inheritance sentence (see "Conflicts / pending").
- **Width.** The statement page calls the value `SQLULEN` and the connection
  page calls it `SQLUINTEGER`. `SQLGetStmtAttr`'s argument rule explicitly
  allows a driver to write only the lower 32 bits of a `SQLULEN` value, so the
  host writes `METADATA_ID` at 4 bytes (`SQLUINTEGER`) at both scopes through
  the existing `value_width`; `BufferLength`/`StringLengthPtr` are unused. An
  application passes an `SQLULEN`/`SQLUINTEGER` buffer and observes the value
  0 or 1.
- **Errors.** Set with a value other than 0/1 is `HY024` from the sidecar, with
  the diagnostic posted on the handle and the stored value unchanged. Get
  always succeeds with the stored/effective integer once the handle and
  connection are valid. Transport failure `08S01`, deadline `HYT01`, malformed
  reply `HY000` follow the shared wire mapping.

### Catalog identifier semantics (effective `SQL_TRUE`)

The attribute applies to the ten catalog functions (`SQLTables`, `SQLColumns`,
`SQLPrimaryKeys`, `SQLForeignKeys`, `SQLStatistics`, `SQLSpecialColumns`,
`SQLProcedures`, `SQLProcedureColumns`, `SQLTablePrivileges`, and
`SQLColumnPrivileges`, ANSI and wide forms alike). The sidecar resolves the
statement's effective value and applies it to the forwarded filters:

- **Identifier arguments.** With effective `SQL_TRUE`, every identifier argument
  listed in the reference table above is treated as an identifier:
  `SQLTables` (CatalogName, SchemaName, TableName), `SQLColumns` (all four),
  `SQLPrimaryKeys` (all three), `SQLForeignKeys` (all six), `SQLStatistics`
  (all three), `SQLSpecialColumns` (all three), `SQLProcedures` (all three),
  `SQLProcedureColumns` (all four), `SQLTablePrivileges` (all three), and
  `SQLColumnPrivileges` (all four). The `TableType` argument of `SQLTables` is a
  value list and is not affected by the attribute.
- **Normalization.** A nondelimited identifier string has trailing spaces
  removed and is folded to uppercase; comparison with catalog names is
  case-insensitive. A delimited string (quoted with the driver's
  `SQL_IDENTIFIER_QUOTE_CHAR`, which flex reports as `"`) has leading and
  trailing spaces removed and is taken literally between the delimiters
  (case-sensitive). The underscore and percent sign are actual characters, not
  wildcards, in both forms. A zero-length string is the empty identifier (it
  does not match a non-empty name).
- **Null-pointer rule.** With effective `SQL_TRUE`, a null pointer for any
  identifier argument is `SQL_ERROR`/`HY009` from the sidecar (the host
  forwards a null as the absent proto field; no host pre-check). `CatalogName`
  is included because the host's `SQL_CATALOG_NAME` returns `"Y"`; this applies
  to all ten functions. The required ordinary arguments are `HY009` regardless
  of the attribute (`SQLColumnPrivileges.TableName`, `SQLPrimaryKeys.TableName`,
  `SQLSpecialColumns.TableName`, `SQLStatistics.TableName`, and
  `SQLForeignKeys.PKTableName`/`FKTableName`; both table names null in
  `SQLForeignKeys` is `HY009` too). Under `SQL_FALSE`, a non-required null
  filter is unconstrained and a single null `SQLForeignKeys` table name keeps
  its mode-selection meaning.
- **`SQL_FALSE` unchanged.** With effective `SQL_FALSE` (the default) the
  existing pattern/ordinary/literal/value-list semantics are unchanged: see
  each catalog spec's filter rules; the baseline scenarios never set the
  attribute and stay green.
- **`TableType` unaffected.** `SQLTables`' `TableType` is a value list in both
  modes: a null pointer or `SQL_ALL_TABLE_TYPES` selects all table types,
  `SQL_TRUE` does not treat its `%`/`_` as identifier text, and
  `SQLTables`' value-list parsing is unchanged.
- **Enumeration special values.** The reference states the `SQL_ALL_CATALOGS` /
  `SQL_ALL_SCHEMAS` / `SQL_ALL_TABLE_TYPES` special semantics without saying
  whether `SQL_ATTR_METADATA_ID = SQL_TRUE` preserves them, while the identifier
  rule says `%` is a literal character under `SQL_TRUE`. The architect confirmed
  flex's resolution on 2026-12-24 (no deferred item remains): because
  `SQL_ALL_CATALOGS` and `SQL_ALL_SCHEMAS` are the string `"%"` in the
  `CatalogName`/`SchemaName` identifier argument, under `SQL_TRUE` they are
  literal identifier text, not enumerations, so `SQLTables("%", "", "")` seeks a
  catalog literally named `%` and returns zero rows from the fixture catalog;
  `SQL_ALL_TABLE_TYPES` is a `TableType` value-list constant and remains
  unaffected. The sample backends' Power BI schema-level divergence (empty
  schema together with empty table under a concrete catalog) is a `SQL_FALSE`
  pattern-mode behavior; under `SQL_TRUE` empty strings are empty identifiers
  and return no rows. The existing tests prove this resolution:
  `sdk/abi-tests/tests/catalog_tables_columns.rs::tables_metadata_id_true_all_catalogs_literal`
  and `::tables_metadata_id_true_table_type_unaffected`,
  `test-harness/src/bin/mock_sidecar/handlers/catalog.rs::tables_metadata_id_true_disables_special_enumerations`,
  and `test-harness/tests/statement_tables.rs::tables_metadata_id_true_all_catalogs_literal`,
  `::tables_metadata_id_true_table_type_unaffected`, and
  `::tables_metadata_id_schema_enumeration_false_only`.
- **Error source.** With effective `SQL_TRUE` the sidecar returns `HY009` for a
  null identifier before matching; the host maps the reply's SQLSTATE/message.
  For a required table name the existing host/required-argument path may still
  return `HY009` (same SQLSTATE and outcome). The open-cursor `24000` gate
  precedes the sidecar request as before.

## Host-owned statement behavior

### Explicit application-descriptor assignment

`ValuePtr` is an `SQLHDESC` for these four attributes; no sidecar frame is
sent. For `SQL_ATTR_APP_ROW_DESC` and `SQL_ATTR_APP_PARAM_DESC`:

- An explicitly allocated descriptor on the statement's connection is
  associated with the statement and the call returns `SQL_SUCCESS`.
  `SQLGetStmtAttr` then returns that handle.
- `SQL_NULL_DESC` (a null handle), or the statement's originally allocated
  implicit ARD/APD handle, dissociates a previously associated explicit
  descriptor and reverts the statement to its implicit descriptor. The call
  returns `SQL_SUCCESS`; `SQLGetStmtAttr` returns the implicit handle.
- An implicitly allocated descriptor of another statement, or the statement's
  other implicit descriptor (the APD passed to `SQL_ATTR_APP_ROW_DESC` or the
  ARD passed to `SQL_ATTR_APP_PARAM_DESC`), is `SQL_ERROR`/`HY017`.
- An explicitly allocated descriptor that is not on the statement's connection
  is `SQL_ERROR`/`HY024`.
- `SQL_ATTR_IMP_ROW_DESC` and `SQL_ATTR_IMP_PARAM_DESC` are read-only:
  `SQLSetStmtAttr` on either is `SQL_ERROR`/`HY017`; `SQLGetStmtAttr` returns
  the implicit handle.

The association is a pointer swap on the statement, so the rest of the
statement reads and writes route through the associated descriptor:

- `SQLBindCol` and the ARD header attributes (`SQL_ATTR_ROW_BIND_TYPE`,
  `SQL_ATTR_ROW_BIND_OFFSET_PTR`, `SQL_ATTR_ROW_ARRAY_SIZE`) read and write
  the associated ARD; `SQLBindParameter` and the APD header attributes read
  and write the associated APD.
- `SQLFetch` writes the associated ARD's bindings and reads its bind type and
  bind offset; `SQLExecDirect`/`SQLExecute` snapshot the associated APD's
  parameter bindings.
- `SQLFreeStmt(SQL_UNBIND)` clears the associated ARD's ordinary column
  bindings and resets its `SQL_DESC_COUNT` to 0, but keeps the bookmark record
  and its binding (the reference does not unbind the bookmark column);
  `SQLFreeStmt(SQL_RESET_PARAMS)` clears the associated APD and resets its
  `SQL_DESC_COUNT`.
- A change made through one statement is visible to every other statement
  sharing the explicit descriptor (the reference's Caution); a statement
  attribute corresponding to a header field reverts to the implicit
  descriptor's value when the explicit descriptor is dissociated.
- `SQLFreeHandle(SQL_HANDLE_DESC)` on an associated explicit descriptor
  dissociates it from every statement that used it; each statement reverts to
  its implicit ARD/APD. `SQLDisconnect` already invalidates the connection's
  live statements and explicit descriptors.

### Stored host-owned attributes

`SQL_ATTR_MAX_ROWS` caps a result set, including the catalog results installed
by `SQLGetTypeInfo`, `SQLTables`, and `SQLColumns`. The cap is applied when the
result is installed and again whenever a later page arrives, so it holds across
`SQLFetch` page boundaries; reaching the cap turns the next fetch into
`SQL_NO_DATA` without asking the sidecar for another page. It tracks two
values: the application's requested limit and the effective limit the open
cursor was installed with. A set with no cursor open is `SQL_SUCCESS`, is
stored as the request, and applies to the next result set. A set while a cursor
is open returns `SQL_SUCCESS_WITH_INFO`/`01S02`: the open cursor keeps the
effective limit it was installed with, `SQLGetStmtAttr` reports that effective
limit (not the newly requested one) while the cursor is open, and the requested
value is recorded. Closing the cursor restores the requested value, so the get
reports it again; both `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` take this
path. The next execute installs the requested limit, and a set made while that
new cursor is open substitutes again. A negative value is `SQL_ERROR`/`HY024`
and leaves both values unchanged.

`SQL_ATTR_KEYSET_SIZE` is host-owned for the same lifetime reason: the host
observes its own cursor close, which a sidecar cannot. Setting it is accepted at
any time; it is not one of the four cursor-shaping attributes, so it is never
`24000` or `HY011`. Zero is applied and stored. A positive value returns
`SQL_SUCCESS_WITH_INFO`/`01S02` with the substitute 0, whether or not a cursor
is open: while that substitute is in effect `SQLGetStmtAttr` reports 0 and the
cursor uses 0, and the requested positive value is recorded. Closing the cursor
(`SQLCloseCursor` or `SQLFreeStmt(SQL_CLOSE)`) restores the requested positive
value, and the next execute re-applies the 0 substitute for that cursor. A
negative value is `SQL_ERROR`/`HY024` and leaves both values unchanged.

`SQL_ATTR_QUERY_TIMEOUT` accepts every non-negative value and stores it (0
means no deadline). A negative value is `HY024` and leaves the stored value
unchanged. There is no `01S02` substitution because this driver defines no
data-source minimum or maximum; the reference's substitution row applies only
when such bounds exist. This is the current behavior and the reference
reading (the reference's 01S02 clause is conditional).

`SQL_ATTR_ROW_ARRAY_SIZE` (and the `SQL_ROWSET_SIZE` alias) accepts every value
at or above 1 and stores it; 0 or a negative value is `HY024` and leaves the
stored header unchanged. There is no `01S02` substitution because the driver
defines no maximum rowset size; the reference's substitution clause is
conditional on exceeding the data source's maximum.

Integer output widths: `SQL_ATTR_MAX_ROWS`, `SQL_ATTR_KEYSET_SIZE`,
`SQL_ATTR_ROW_ARRAY_SIZE`, `SQL_ATTR_ROW_NUMBER`, and `SQL_ATTR_MAX_LENGTH` are
`SQLULEN`; `SQL_ATTR_QUIET_MODE` and `SQL_ATTR_ROW_BIND_OFFSET_PTR` are
`SQLPOINTER`; the rest (`SQL_ATTR_ROW_BIND_TYPE` and host-owned
`SQL_ATTR_ASYNC_ENABLE` included) are `SQLUINTEGER`. The four descriptor
attributes write an `SQLHDESC` (pointer-width) value. For a forwarded get the
host keeps the same width map (`NOSCAN`, `USE_BOOKMARKS`, and
`ENABLE_AUTO_IPD` are `SQLUINTEGER`). The widths are pinned by unit tests.

`SQL_ATTR_ROW_BIND_TYPE` stores the associated ARD's header field
`SQL_DESC_BIND_TYPE` and `SQL_ATTR_ROW_BIND_OFFSET_PTR` stores its
`SQL_DESC_BIND_OFFSET_PTR`; both accept a
set while prepared or with a cursor open, send nothing to the sidecar, and are
read back by `SQLGetStmtAttr`. In row-wise mode (`SQL_ATTR_ROW_BIND_TYPE` above
0) `SQLFetch` reads the offset fresh on each call and adds it to every bound
data and indicator address; the stored row size does not itself shift a
single-row fetch. In column-wise mode (`SQL_BIND_BY_COLUMN`) the binding offset
is 0, so the pointer is stored and read back but neither applied nor
dereferenced. The full rules are in
`docs/test-specs/phase-5/sql-row-wise-binding.md` (reference-derived, no
capture).

`SQL_ATTR_CONCURRENCY` is host-owned and follows the reference's ordered
substitution. Flex supports only `SQL_CONCUR_READ_ONLY` (the static cursor is
read-only), so the reference's alternatives are themselves unsupported: the
`SQL_CONCUR_VALUES` substitute (`SQL_CONCUR_ROWVER`) and the `SQL_CONCUR_LOCK`
alternatives (`SQL_CONCUR_ROWVER` then `SQL_CONCUR_VALUES`) cannot be provided,
and the driver falls back to `SQL_CONCUR_READ_ONLY`, the only concurrency it
supports. Setting `SQL_CONCUR_VALUES`, `SQL_CONCUR_ROWVER`, or
`SQL_CONCUR_LOCK` returns `SQL_SUCCESS_WITH_INFO`/`01S02`, and `SQLGetStmtAttr`
reads back `SQL_CONCUR_READ_ONLY`; setting `SQL_CONCUR_READ_ONLY` returns
`SQL_SUCCESS` and reads back unchanged. The reference requires "a different
concurrency" when the requested one is unsupported and does not name a value
for the case where no ordered alternative is supported, so read-only is the
driver-defined fallback under that rule. The substitute is temporary per the
reference's `01S02` rule: it is valid until the cursor closes, and closing the
cursor (`SQLCloseCursor` or `SQLFreeStmt(SQL_CLOSE)`) restores the
application's requested value so `SQLGetStmtAttr` reports it again (ADR 0010
decision 2). Opening the next cursor re-applies the substitution, so the
read-back is read-only again while that cursor is open. This is
reference-permitted, not a deviation from the reference.

`SQL_ATTR_CURSOR_SCROLLABLE` and `SQL_ATTR_CURSOR_SENSITIVITY` do not
`01S02`-substitute on their own: an unsupported value is `SQL_ERROR`/`HYC00`
per ADR 0010. Their effective values follow the cursor-type/concurrency
consistency table and are restored with it when the cursor closes.
`SQL_ATTR_QUERY_TIMEOUT`, `SQL_ATTR_ROW_ARRAY_SIZE`, and `SQL_ATTR_MAX_LENGTH`
do not substitute in this driver because it defines no data-source bounds;
`SQL_ATTR_MAX_LENGTH` is host-owned and stores every requested value (see
"SQL_ATTR_MAX_LENGTH semantics").

Setting `SQL_ATTR_CONCURRENCY`, `SQL_ATTR_CURSOR_TYPE`,
`SQL_ATTR_SIMULATE_CURSOR`, or `SQL_ATTR_USE_BOOKMARKS` while a cursor is open is
`24000`; on a prepared statement it is `HY011`. Both are checked before the
value, and hold even for a set to the current value. For `SIMULATE_CURSOR` and
`USE_BOOKMARKS` the gate runs before the forwarded request, so a gated call
sends no frame.

Statement attributes require an open connection. A stale handle, a null handle,
or a statement whose connection was disconnected is `SQL_INVALID_HANDLE`.

## Connection attribute scope (ADR 0012)

The connection forms move to the same messages as the statement slice. The host
forwards the raw `SQL_ATTR_*` identifier and raw value with
`scope = ATTRIBUTE_SCOPE_CONNECTION` and `statement_id = 0`; the sidecar owns
validation, the per-connection store, and readback. Behavior is preserved: the
same return codes and SQLSTATEs come back, now from the sidecar policy for the
forwarded set. The host never pre-checks a forwarded value; a sidecar rejection
is mapped from the reply (ADR 0012 decision 5).

`SQL_ATTR_ASYNC_ENABLE` (id 4) is the exception: this merged slice makes it
host-owned at connection scope as well as statement scope (no frame), storing
`SQL_ASYNC_ENABLE_OFF` (0) and `SQL_ASYNC_ENABLE_ON` (1) and returning `HY024`
for any other value. The connection value is the default for statements with no
statement-level override (see "Asynchronous execution semantics").

No new SQL Server capture is added. The values are driver-defined, so the
capture is not an oracle; the reference is explicit for `HY024`/`HYC00`/
`HY092`/`HY009`/`HY090`/`24000`, and the existing SDK/ABI tests pin today's
outcomes.

### Host-owned connection behavior (ADR 0012 decision 2; no frame)

The host keeps only what its own machinery needs. Each item below is answered
locally and sends no attribute request.

| Concern | Host behavior |
|---|---|
| `SQL_ATTR_CONNECTION_DEAD` (1209) | get: `SQL_CD_FALSE` while connected, `SQL_CD_TRUE` otherwise (including an allocated-but-unconnected DBC and after disconnect). Set: `HY092` (read-only). |
| Pending-result `24000` | `SQL_ATTR_CURRENT_CATALOG` with any live statement on the connection holding a result is `SQL_ERROR`/`24000`, before the pointer/length checks. |
| `SQL_ATTR_PACKET_SIZE` after connect | `SQL_ERROR`/`HY011` before the value check; a pre-connect set is forwarded. |
| Handle/connection-state gate | Null, wrong-type, freed, or stale DBC is `SQL_INVALID_HANDLE` with no diagnostic. A disconnected DBC stays valid, so the forms work before `SQLConnect` and after `SQLDisconnect`. |
| Character ABI for `SQL_ATTR_CURRENT_CATALOG` | The host reads the application pointer (ANSI bytes or UTF-16LE units) and forwards the decoded UTF-8 `text`. A non-null pointer with a negative length other than `SQL_NTS`, or an odd wide byte count, is `HY090` with no frame. A null pointer forwards the `null` oneof. On get the host encodes the reply text to the active code page or UTF-16LE, truncates with `01004`, and reports the untruncated byte count; a negative ANSI `BufferLength` or a negative/odd wide `BufferLength` is `HY090` with nothing written. |
| Deadline mirror | The host records `SQL_ATTR_LOGIN_TIMEOUT` and `SQL_ATTR_CONNECTION_TIMEOUT` in a local mirror when the forwarded set succeeds, and never answers a get from it. The mirror supplies the connect/auth deadline (`LOGIN_TIMEOUT`) and the connection-attribute/catalog/info deadline (`CONNECTION_TIMEOUT`; `None` at 0). A rejected set leaves the mirror unchanged. |
| `SQL_ATTR_ASYNC_ENABLE` (4) | Host-owned per-connection default for statements. Get returns the stored value (default `SQL_ASYNC_ENABLE_OFF`, 0) at the 4-byte `SQLUINTEGER` width used for this attribute. Set accepts `SQL_ASYNC_ENABLE_OFF` (0) or `SQL_ASYNC_ENABLE_ON` (1) and stores it; any other value is `HY024` and leaves the value unchanged. Works before connect and after disconnect; no frame. The connection value is inherited by a statement with no statement-level override (effective statement value = statement override if set, else connection value). |

`SQL_ATTR_QUERY_TIMEOUT` (0) is a statement attribute, not a connection
attribute. At connection scope it is forwarded like any other identifier and
the sidecar returns `HY092`; the ODBC 2.x statement options (`SQL_ATTR_MAX_ROWS`
(1), `SQL_ATTR_NOSCAN` (2), and the rest) are the same. `SQL_ATTR_ASYNC_ENABLE`
(4) and `SQL_ATTR_METADATA_ID` (10014) are the two statement attributes that are
also connection attributes (reference); `ASYNC_ENABLE` is host-owned at both
scopes and `METADATA_ID` is forwarded at both scopes.

### Forwarded connection attributes (sidecar policy)

Sent as `SetAttributeRequest` (`integer` for every id except the catalog,
`text`/`null` for the catalog) and `GetAttributeRequest`. Identifiers are the
Windows SDK values in `sdk/src/odbc/mod.rs`.

| Attribute (id) | Set | Get |
|---|---|---|
| `SQL_ATTR_ACCESS_MODE` (101) | `SQL_MODE_READ_WRITE`/`SQL_MODE_READ_ONLY` stored; any other value `HY024` | the stored value (default `SQL_MODE_READ_WRITE`) |
| `SQL_ATTR_AUTOCOMMIT` (102) | `SQL_AUTOCOMMIT_ON` stored; `SQL_AUTOCOMMIT_OFF` `HYC00`; any other value `HY024` | `SQL_AUTOCOMMIT_ON` |
| `SQL_ATTR_LOGIN_TIMEOUT` (103) | a non-negative value stored; a negative value `HY024` | the stored value (default 0) |
| `SQL_ATTR_CONNECTION_TIMEOUT` (113) | a non-negative value stored; a negative value `HY024` | the stored value (default 0) |
| `SQL_ATTR_PACKET_SIZE` (112) | a non-negative value stored; a negative value `HY024` (the `HY011` after connect is host-side) | the stored value (default 0) |
| `SQL_ATTR_QUIET_MODE` (111) | any pointer-width value stored (including zero) | the stored value at `SQLPOINTER` width |
| `SQL_ATTR_CURRENT_CATALOG` (109) | `text` stored; `null` `HY009`; an `integer` value `HY024` | the stored text; `NO_DATA` when never set |
| `SQL_ATTR_TXN_ISOLATION` (108) | `SQL_TXN_READ_COMMITTED` stored; the other defined levels (`READ_UNCOMMITTED`, `REPEATABLE_READ`, `SERIALIZABLE`) `HYC00`; any other value `HY024` | `SQL_TXN_READ_COMMITTED` |
| `SQL_ATTR_DISCONNECT_BEHAVIOR` (114) | `SQL_DRIVER_NOPROMPT` stored; the other defined modes (`COMPLETE`, `PROMPT`, `COMPLETE_REQUIRED`) `HYC00`; any other value `HY024` | `SQL_DRIVER_NOPROMPT` |
| `SQL_ATTR_AUTO_IPD` (10001) | `HY092` (read-only) | 0 |
| `SQL_ATTR_METADATA_ID` (10014) | `SQL_FALSE` (0) and `SQL_TRUE` (1) stored; any other value `HY024` (stored value unchanged) | the stored value (default `SQL_FALSE`, 0), written at 4 bytes (`SQLUINTEGER`) |
| `SQL_ATTR_TRACE` (104), `SQL_ATTR_TRACEFILE` (105), `SQL_ATTR_TRANSLATE_LIB` (106), `SQL_ATTR_TRANSLATE_OPTION` (107), `SQL_ATTR_ODBC_CURSORS` (110), `SQL_ATTR_ENLIST_IN_DTC` (1207), `SQL_ATTR_ENLIST_IN_XA` (1208) | `HYC00` | `HYC00` |
| any other identifier, including `SQL_ATTR_QUERY_TIMEOUT` (0) and the other ODBC 2.x statement ids at connection scope | `HY092` | `HY092` |

"The same errors on get" means the attributes that error on set (the seven
trace/translation/cursor-library/enlistment ids, `AUTO_IPD`, and an unknown
identifier) return the same `HYC00`/`HY092` on get; the value attributes
(including `METADATA_ID`) return their stored/default value. `HY024` is a
set-side value check. `SQL_ATTR_ASYNC_ENABLE` is host-owned (see the host-owned
table above) and is not forwarded; the mock and Java sample reproduce the rest
of this table exactly as full backends; the reduced Rust and C# starters return
`HYC00` for forwarded attributes (ADR 0015).

### Wire contract (ADR 0012)

- Messages: `SetAttributeRequest` and `GetAttributeRequest` carry
  `scope = ATTRIBUTE_SCOPE_CONNECTION` (1), `connection_id`, `statement_id = 0`,
  and `attribute` as an `int32` raw ODBC `SQL_ATTR_*`. `SetAttributeRequest`
  carries `value`: `text` (UTF-8) for `SQL_ATTR_CURRENT_CATALOG`, `null` for a
  null catalog `ValuePtr`, and `integer` (the raw `SQLPOINTER`/`SQLULEN`/
  `SQLUINTEGER` zero-extended) for everything else. The response is
  `AttributeResponse` with the get value oneof (`integer` or `text`) on success.
- Envelope entries: `set_attribute = 38`, `get_attribute = 39`, response
  `attribute = 16` — the ones that landed with the statement slice. No proto
  message or vocabulary is added.
- Per-connection store: keyed by `connection_id`, created when the sidecar
  answers `alloc_connect` (sent by `SQLAllocHandle(SQL_HANDLE_DBC)`) and cleared
  by `free_connect`. It survives `connect` and `disconnect`, so a pre-connect
  set and a post-disconnect get read the same value. Connection-scope requests
  do not require the `connected` flag. An unknown `connection_id` is `HY000`
  (the host's DBC-validity gate makes a released id unreachable).
- Host-only environment: a DBC allocated from a config-failed environment has
  no sidecar channel. The host-owned `SQL_ATTR_CONNECTION_DEAD` and the gates
  still answer; a forwarded attribute has no transport and follows the
  statement slice's no-transport mapping (`SQL_ERROR`/`08S01`). This is a
  host-only edge, not a reference or capture case.
- Deadline: a connection attribute request uses the mirrored
  `SQL_ATTR_CONNECTION_TIMEOUT` (`None` when 0) (ADR 0012 decision 6). A missed
  deadline is `SQL_ERROR`/`HYT01` (the settled connection-timeout source in
  `docs/archive/deferred.md`, 2026-12-08); a transport failure is `SQL_ERROR`/`08S01`
  with the sidecar shut down.
- Status/SQLSTATE mapping (ADR 0012 decision 5): `success` with success/
  unspecified → `SQL_SUCCESS`; `SUCCESS_WITH_INFO` → `SQL_SUCCESS_WITH_INFO`
  with the reply's diagnostic; `NO_DATA` → `SQL_NO_DATA`; failure →
  `SQL_ERROR` with the reply's SQLSTATE and message; unexpected or malformed
  reply → `SQL_ERROR`/`HY000`; transport failure → `SQL_ERROR`/`08S01`.
- No capability bit: the envelope stays protocol version 1 and the hello
  exchange is unchanged; a sidecar that does not understand the entry answers a
  protocol/empty-body error, mapped to `HY000`.

### Host behavior contract

`SQLSetConnectAttr` / `SQLSetConnectAttrW` (the shared `set_connect_attr`
body):

1. Handle: `guard_with_handle(SQL_HANDLE_DBC, ...)`; invalid → `SQL_INVALID_HANDLE`,
   no diagnostic.
2. Clear diagnostics.
3. Host gates, before any frame: the pending-result `24000` for
   `SQL_ATTR_CURRENT_CATALOG`, the post-connect `HY011` for
   `SQL_ATTR_PACKET_SIZE`, and the read-only `HY092` for
   `SQL_ATTR_CONNECTION_DEAD`.
4. `SQL_ATTR_CURRENT_CATALOG`: a null pointer sends the `null` oneof; a non-null
   pointer with a bad length is host `HY090`; otherwise decode to UTF-8 and
   send `text`.
5. `SQL_ATTR_ASYNC_ENABLE`: host-local, no frame. `SQL_ASYNC_ENABLE_OFF` (0)
   and `SQL_ASYNC_ENABLE_ON` (1) are stored; any other value is `HY024` with no
   change; `SQL_SUCCESS`.
6. Every other non-host-owned identifier: send `integer` with the raw
   pointer-width value. `StringLength` is ignored for an integer attribute
   (reference).
7. Send under the mirrored connection-timeout deadline and map the reply. On
   `SQL_SUCCESS`, update the local deadline mirror for `LOGIN_TIMEOUT` and
   `CONNECTION_TIMEOUT`; on any failure it is unchanged. No forwarded value is
   pre-checked.

`SQLGetConnectAttr` / `SQLGetConnectAttrW` (the shared `get_connect_attr`
body):

1. Handle gate, then clear diagnostics.
2. `SQL_ATTR_CONNECTION_DEAD` is answered locally (no frame).
3. `SQL_ATTR_ASYNC_ENABLE` is answered locally from the host-owned connection
   store (default `SQL_ASYNC_ENABLE_OFF`, 0) at the 4-byte width; no frame.
4. Every other identifier is forwarded as `GetAttributeRequest` with connection
   scope; no value is pre-checked.
5. Map the reply. `NO_DATA` is `SQL_NO_DATA` with nothing written (the unset
   `SQL_ATTR_CURRENT_CATALOG`). A success reply without a value is malformed
   (`HY000`).
6. Write the output. Integer attributes use `value_width` (`QUIET_MODE` is
   `SQLPOINTER`, the rest are `SQLUINTEGER`; `ASYNC_ENABLE` is 4 bytes) and
   ignore `BufferLength` and `StringLengthPtr`. `SQL_ATTR_CURRENT_CATALOG` uses
   the character rules above (`01004` with the untruncated byte count; `HY090`
   for a negative or, on the wide form, odd `BufferLength`).

The connection forms are accepted on an allocated-but-never-connected DBC and
after `SQLDisconnect`; the reference's `08003` applies only to attributes whose
behavior needs an open connection, and none of the recorded ones does.
`SQL_ATTR_PACKET_SIZE` is the reference-named exception: it must be set before
the connection opens, and a later set is `HY011`. `SQL_ATTR_CURRENT_CATALOG` is
an informational string for the fixture backend, which exposes no catalog
hierarchy; setting it stores the string and changing it has no other sidecar
effect, but the reference's pending-result-set gate still applies (`24000`).
Reading the catalog before it is set is `SQL_NO_DATA`, because the attribute has
no default. Setting it to an empty string is a legal set: the get then returns
`SQL_SUCCESS` with length 0.

## SQL_ATTR_MAX_LENGTH semantics

`SQL_ATTR_MAX_LENGTH` (id 3) is a host-owned statement attribute (moved from
the forwarded set; ADR 0012 decision 2). No `SetAttributeRequest` or
`GetAttributeRequest` frame is sent for id 3. At connection scope it is not
accepted: the forwarded identifier is unknown to the sidecar (`HY092`), like
`SQL_ATTR_QUERY_TIMEOUT`.

### Storage and read-back

- Default 0 (unlimited). The stored value is the application's `SQLULEN`
  value; any value is accepted (no `HY024`, no `01S02` substitution) because
  this driver defines no data-source minimum or maximum. A set on an open
  cursor is accepted immediately with `SQL_SUCCESS` (no `01S02` and no reset).
- `SQLGetStmtAttr` returns the stored value at the `SQLULEN` width (8 bytes on
  x64); `BufferLength` and `StringLengthPtr` are ignored (integer attribute)
  and a null output pointer writes nothing and succeeds. No frame, no report
  line.
- The value persists until changed or `SQLFreeHandle(SQL_HANDLE_STMT)`;
  `SQLFreeStmt(SQL_CLOSE/SQL_UNBIND/SQL_RESET_PARAMS)` does not reset it
  (reference comment on statement attributes).

### What MAX_LENGTH truncates (reference byte semantics)

The reference applies `SQL_ATTR_MAX_LENGTH` to a column that "contains
character or binary data" (source SQL type character or binary:
`SQL_CHAR`/`VARCHAR`/`LONGVARCHAR`, the wide character family, and
`SQL_BINARY`/`VARBINARY`/`LONGVARBINARY`, including driver-specific
character/binary type codes). Numeric, bit, date/time, timestamp, interval, and
GUID source columns are not affected.

The cap is **source bytes, before conversion**:

- **`SQLGetData` step 3:** "If the SQL_ATTR_MAX_LENGTH statement attribute is
  set to a nonzero value, if the column contains character or binary data, and
  if `SQLGetData` has not previously been called for the column, the data is
  truncated to SQL_ATTR_MAX_LENGTH bytes." This happens before step 4 converts
  the data to `TargetType`.
- **`SQLFetch` step 2:** "If the SQL_ATTR_MAX_LENGTH statement attribute is set
  to a nonzero value and the column contains character or binary data, the data
  is truncated to SQL_ATTR_MAX_LENGTH bytes." This happens before step 3
  converts the data for the bound C target.

So the attribute counts bytes of the **source** column value (the value before
conversion), not bytes of the converted C output. Truncation happens only when
the available source data is longer than `SQL_ATTR_MAX_LENGTH`; if the source
length is at or below the attribute (or the attribute is 0), the value is
unchanged and the normal conversion/indicator rules apply. The reference
describes the attribute as intended to truncate on the server before network
transfer and says the driver may not know the actual length; flex has the full
value in memory and performs the same step order host-side before converting.

Flex source-byte rule (the reference is silent on the source encoding and on a
cap inside a multi-byte character because its model has the data source cut
bytes before transfer): for a character source the host counts the UTF-8 bytes
of the wire `text` value and keeps the longest valid UTF-8 prefix at or below
`SQL_ATTR_MAX_LENGTH` bytes (never splitting a code point or emitting invalid
bytes); for a binary source it keeps the first `SQL_ATTR_MAX_LENGTH` raw bytes.
After that truncation the value is converted normally, and the converted output
is capped only by the normal `BufferLength` rules below.

### `SQLGetData`

- Applies on the **first `SQLGetData` call for the column** (reference step 3:
  "if SQLGetData has not previously been called for the column"). Later
  continuation calls for that column read parts of the already-truncated value
  and do not re-apply the cap; changing the attribute between calls does not
  re-truncate that column. Fetching a new row or replacing the page/execute
  resets the column read state, so the next row's first call applies the current
  attribute.
- If `MAX_LENGTH` truncates and the application buffer is large enough for the
  converted result: **`SQL_SUCCESS`**, no `01004` and no `01S07` for the
  attribute truncation (step 8: "If data is truncated without loss of
  significance due to the SQL_ATTR_MAX_LENGTH statement attribute, SQLGetData
  returns SQL_SUCCESS and does not return SQLSTATE 01004"). The indicator
  receives the **attribute value**, not the actual untruncated length (step 7:
  "If data was truncated due to the SQL_ATTR_MAX_LENGTH statement attribute,
  the value of this attribute - as opposed to the actual length - is placed in
  *StrLen_or_IndPtr*"). For continuation calls the indicator follows the
  normal part rule (length available at the start of that call).
- If no `MAX_LENGTH` truncation happened (attribute 0 or source length at or
  below the attribute) and the application buffer is too small, normal
  `BufferLength` truncation applies: character data is cut to
  `BufferLength - 1` bytes plus NUL, binary to `BufferLength` bytes,
  `SQL_SUCCESS_WITH_INFO`/**`01004`**, and the indicator is the converted length
  before the `BufferLength` truncation. Fixed-length C targets ignore
  `BufferLength` and are never BufferLength-truncated (step 5).
- If both happen (the source was truncated by `MAX_LENGTH` and the converted
  result is still larger than the application buffer): the `BufferLength`
  truncation still returns `SQL_SUCCESS_WITH_INFO`/`01004` for the size loss,
  and the indicator remains the `MAX_LENGTH` attribute value per step 7's
  MAX_LENGTH sentence.
- NULL data remains `SQL_NULL_DATA` with `22002` for a null indicator pointer;
  `MAX_LENGTH` does not change the NULL path.
- Source columns that are not character/binary are unaffected.

### `SQLBindCol` / `SQLFetch` / `SQLFetchScroll`

- Applies on **every row** while a character/binary column is bound: the source
  value is truncated to `SQL_ATTR_MAX_LENGTH` source bytes before conversion for
  that row (reference step 2). It is not a once-per-column state.
- If `MAX_LENGTH` truncates and the bound buffer is large enough:
  **`SQL_SUCCESS`** with no `01S07` and no `01004` (step 7: "If data is
  truncated because of the SQL_ATTR_MAX_LENGTH statement attribute, SQLFetch
  returns SQL_SUCCESS and does not return SQLSTATE 01S07 ... or SQLSTATE
  01004"). The length/indicator buffer receives the **attribute value**, not the
  actual length (step 6: "the value of this attribute is put in the
  length/indicator buffer instead of the actual length"). An indicator-only
  binding writes that length/indicator value and no data buffer.
- If no `MAX_LENGTH` truncation happened and the bound buffer is too small,
  normal `BufferLength` truncation applies: character data is cut to
  `BufferLength - 1` bytes plus NUL and binary to `BufferLength` bytes,
  `SQL_SUCCESS_WITH_INFO`/`01004` (row-level `01004`/`SQL_ROW_SUCCESS_WITH_INFO`
  for a multirow rowset), and the indicator is the converted length before the
  `BufferLength` truncation. Fixed-length C targets ignore `BufferLength`.
- If both happen, the `BufferLength` truncation still yields
  `SQL_SUCCESS_WITH_INFO`/`01004`, and the indicator remains the `MAX_LENGTH`
  attribute value per step 6's MAX_LENGTH sentence.
- `SQLFetchScroll` and `SQLExtendedFetch` use the same bound-column conversion
  path, so the rule is identical. Non-character/binary columns and unbound
  columns retrieved later via `SQLGetData` follow their own rules (`SQLGetData`
  applies the cap on its first call for the column).

## Asynchronous execution semantics

This slice implements statement-level asynchronous execution
(`SQL_ASYNC_MODE` returns `SQL_AM_STATEMENT`) host-locally, with no wire
protocol change. The design is recorded in ADR 0002 §8 as amended (2026-12-24),
with the accompanying grill notes in
`docs/adr/grill-notes/0002-ipc-concurrency-cancellation-grill-notes.md`: polling maps onto
the existing sidecar round trips without server streaming, the per-environment
single data round-trip slot (ADR 0002) is preserved, and `SQLCancel` remains an
out-of-band control request. No ADR amendment remains deferred.

### `SQL_ASYNC_MODE` info type

`SQLGetInfo(SQL_ASYNC_MODE)` (InfoType 10021, ODBC 3.0) returns
**`SQL_AM_STATEMENT` = 2** as a 4-byte `SQLUINTEGER` (`StringLengthPtr` 4) and
sends no `get_info` request. It is a host-owned driver-capability value like
`SQL_DRIVER_ODBC_VER` and the other host-local `SQLGetInfo` values:
`SQL_SUCCESS` on an allocated-but-never-connected DBC, and `SQL_ERROR`/`08003`
after a later `SQLDisconnect` (the `SQL_ODBC_VER` pre/post exception does not
apply). `SQL_AM_CONNECTION` (1) and `SQL_AM_NONE` (0) are not returned. Numeric
output ignores `BufferLength`; a null `InfoValuePtr` is guarded; a negative
`BufferLength` does not fail numeric output; a stale/null DBC is
`SQL_INVALID_HANDLE`. `docs/test-specs/phase-4/sql-get-info.md` records the
same value (revised from the previous architect default 0).

### `SQL_ATTR_ASYNC_ENABLE` (statement and connection scope, host-owned)

`SQL_ATTR_ASYNC_ENABLE` (id 4) is host-owned at both statement and connection
scope; no `SetAttributeRequest` or `GetAttributeRequest` frame is sent. The
driver reports `SQL_AM_STATEMENT`, so statement-level enabling is supported and
`SQLSetStmtAttr(ASYNC_ENABLE)` is accepted (the reference's polling page says
to set it with `SQLSetStmtAttr` for statement-level execution and returns
`HYC00` only for statement scope when `SQLGetInfo(SQL_ASYNC_MODE)` returns
`SQL_AM_CONNECTION`; the SQLSetStmtAttr attribute-row sentence that calls the
statement attribute read-only for statement-level drivers contradicts that page
and is resolved in favor of the polling page and the architect decision).

- Values: `SQL_ASYNC_ENABLE_OFF` = 0 and `SQL_ASYNC_ENABLE_ON` = 1. Default OFF
  at both scopes. Set stores OFF/ON with `SQL_SUCCESS`; any other value (for
  example 2 or -1) is `SQL_ERROR`/`HY024`, posts the diagnostic, and leaves the
  stored value unchanged.
- Statement scope: the set value is the statement-level override. `SQLGetStmtAttr`
  reports the **effective** value: the statement override when set, otherwise
  the connection-level value; the output is 4 bytes (`SQLUINTEGER`; the
  reference's `SQLULEN` value may be written at the lower 32 bits per the
  SQLGetStmtAttr argument rule), `BufferLength`/`StringLengthPtr` ignored, null
  output guarded.
- Connection scope: `SQLSetConnectAttr` stores the connection value;
  `SQLGetConnectAttr` returns it (default 0) at 4 bytes. It works before
  `SQLConnect` and after `SQLDisconnect` (reference: set before or after
  connection, "Either"), and a set is accepted at any time by flex because it
  is a default for statements, not a connection-level async mode; the
  reference's footnote "SQL_ATTR_ASYNC_ENABLE must be set before there is an
  active statement" gives no SQLSTATE and is not enforced here. Statement and
  connection stores are independent per statement/connection.
- Inheritance mirrors `SQL_ATTR_METADATA_ID`: a new statement has no override
  and inherits the connection value at get/execute time; changing the connection
  value is visible to statements without an override and does not change a
  statement with an override; both directions are supported.
- With effective value OFF (default), every operation executes synchronously as
  today and `SQLCompleteAsync` returns `SQL_ERROR` (see below).

### Async-capable operations (this slice)

When the statement's effective `SQL_ATTR_ASYNC_ENABLE` is ON, these
wire-reaching statement operations run their sidecar request on a host worker
thread and return **`SQL_STILL_EXECUTING` = 2** on the initial call:

- `SQLExecDirect`, `SQLExecDirectW` (`exec_direct`)
- `SQLPrepare`, `SQLPrepareW` (`prepare`)
- `SQLExecute` (`execute`)
- `SQLMoreResults` (`more_results`) when the operation will send a
  `MoreResultsRequest` (an executed statement with a batch); the host-local
  `SQL_NO_DATA` cases (never executed, prepared-not-executed, cursor closed)
  stay synchronous and send nothing.
- the ten catalog functions and their `W` forms: `SQLTables`, `SQLColumns`,
  `SQLPrimaryKeys`, `SQLForeignKeys`, `SQLStatistics`, `SQLSpecialColumns`,
  `SQLProcedures`, `SQLProcedureColumns`, `SQLTablePrivileges`,
  `SQLColumnPrivileges`.
- `SQLFetch` and `SQLFetchScroll` **only when a page fetch is needed** (the
  buffered `Page` reports `has_more`); a buffered row, `SQL_NO_DATA`, or a
  pre-request error executes synchronously as today.
- `SQLDescribeParam`.

Everything else executes synchronously even when async is ON (the reference
explicitly leaves this driver-specific):

- host-local functions: `SQLGetData`, `SQLDescribeCol`/`W`,
  `SQLColAttribute`/`W`, `SQLNumResultCols`, `SQLNumParams`,
  `SQLGetTypeInfo`/`W`, `SQLPutData`, `SQLSetPos(SQL_POSITION)`, and the
  host-local `SQLMoreResults` / buffered-row `SQLFetch` cases above;
- this slice keeps these wire operations synchronous: `SQLSetPos`
  (`SQL_REFRESH`/`SQL_UPDATE`/`SQL_DELETE`), `SQLBulkOperations`, and
  `SQLParamData`. They never return `SQL_STILL_EXECUTING` and keep their
  existing return codes; a follow-up can extend the async set.
- pre-request validation errors are synchronous: handle and connection-state
  errors (`SQL_INVALID_HANDLE`, `08003`), argument validation (`HY009`,
  `HY090`, `HY003`, ...), cursor/prepare gates (`24000`, `HY011`, `HY010`),
  parameter conversion errors, and the `SQL_NEED_DATA` entry path return
  immediately as they do today and start no worker or sidecar request. Only
  once a sidecar request is needed does the call return `SQL_STILL_EXECUTING`.

### Worker, round-trip slot, and polling

- On an async initial call, after the synchronous validation, the host starts a
  worker for the sidecar request and returns `SQL_STILL_EXECUTING`. The worker
  takes the existing per-environment round-trip slot (one data request
  outstanding per environment; ADR 0002 serialization preserved), publishes an
  in-flight record (statement, connection, original function, and the cancel
  target request id), performs the request, stores the result/diagnostics as the
  synchronous path would, and marks completion. The calling thread does not
  hold the data slot or an object lock across the RPC. No server streaming, no
  new proto field, and no new RPC are added.
- Polling the **original function** with the same statement handle completes
  the operation: while the worker is running it returns `SQL_STILL_EXECUTING`;
  when the worker finishes it returns the code the function would have returned
  synchronously (`SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_NO_DATA`,
  `SQL_ERROR` with its SQLSTATE, `SQL_NEED_DATA`, or `HY008` after a cancel),
  installs the result/prepared/executed state, and clears the in-flight record.
  Per the reference, after the handle is validated the driver ignores all other
  arguments of a repeated poll: invalid or different SQL text, pointers, or
  lengths do not produce `HY009`/`HY090`/a different operation while the
  in-flight operation exists. Each repeated original call clears previous
  diagnostic records; when it completes, the operation's diagnostic records are
  on the statement handle.
- `SQLCompleteAsync` (below) is the alternative poll that does not repeat the
  original arguments. Both paths deliver the same final code and state; the
  first delivery clears the in-flight record, after which a repeat of the
  original function is a new operation and `SQLCompleteAsync` returns
  `SQL_NO_DATA`.
- The async worker preserves the existing deadline behavior: the request carries
  the operation's deadline (`SQL_ATTR_QUERY_TIMEOUT`, or the connection deadline
  where the synchronous path uses it); a timeout completes the operation with
  the existing timeout SQLSTATE. A worker waiting for the data slot is still
  cancelable (the queued request is tripped in place as in ADR 0002).

### `SQLCompleteAsync`

Exported as the ANSI named entrypoint (the reference defines no wide form):

```c
SQLRETURN SQLCompleteAsync(
    SQLSMALLINT HandleType,
    SQLHANDLE   Handle,
    RETCODE    *AsyncRetCodePtr);
```

- Added to the DLL exports and to `SQLGetFunctions`: `SQL_API_SQLCOMPLETEASYNC`
  (1551) reports `SQL_TRUE`; the ODBC 3.x all-functions bitmap sets bit 1551;
  the ODBC 2.x array does not represent ids >= 100. Export/supported counts
  become 94 exports and 66 supported ids (30 wide forms unchanged).
- Handle check first: `HandleType` must be `SQL_HANDLE_DBC` or
  `SQL_HANDLE_STMT` and `Handle` must be a valid live handle of that type. Null,
  freed, stale, wrong-type, or other `HandleType` values are
  `SQL_INVALID_HANDLE` with no diagnostic.
- A null `AsyncRetCodePtr` is `SQL_ERROR` with no diagnostic (never
  dereferenced).
- A valid DBC handle (no connection-level async operation in this slice; async
  processing is not enabled for connection operations) is `SQL_ERROR` with no
  diagnostic, even when the connection's `SQL_ATTR_ASYNC_ENABLE` is ON (that
  value enables statement operations on the connection, not the connection
  handle itself).
- A valid statement handle whose effective `SQL_ATTR_ASYNC_ENABLE` is OFF is
  also `SQL_ERROR` with no diagnostic.
- With async enabled and no operation in progress, `SQLCompleteAsync` returns
  `SQL_NO_DATA` (no diagnostic, nothing written to `AsyncRetCodePtr`).
- With async enabled and an operation in progress, `SQLCompleteAsync` returns
  `SQL_SUCCESS`:
  - while the worker is still running, `*AsyncRetCodePtr = SQL_STILL_EXECUTING`
    (2);
  - when the worker has finished, `*AsyncRetCodePtr` is the operation's final
    return code (including `SQL_SUCCESS_WITH_INFO`, `SQL_NO_DATA`, `SQL_NEED_DATA`,
    or `SQL_ERROR` with `HY008` after a cancel) and the in-flight record is
    cleared; the operation's SQLSTATE/diagnostics are on the statement handle
    via `SQLGetDiagRec`/`SQLGetDiagField` (they belong to the asynchronous
    function, not `SQLCompleteAsync`).
- `SQLCompleteAsync` posts no diagnostic of its own on any return path; when it
  returns `SQL_SUCCESS`, the application obtains the async function's SQLSTATE
  from the statement handle.

### Cancel and in-flight restrictions

- `SQLCancel` / `SQLCancelHandle(SQL_HANDLE_STMT, stmt)` remain allowed while an
  async operation is in flight and remain out of band (not behind the data
  slot). They use the existing cancel behavior (ADR 0002 §5): the target is
  the worker's in-flight sidecar request (or a queued worker request, tripped in
  place without sending its frame); the server answers the in-flight call with
  `HY008`, and the worker completes the operation with `SQL_ERROR`/`HY008`, so
  polling the original function or `SQLCompleteAsync` reports
  `SQL_ERROR`/`HY008`. `SQLCancel` returning `SQL_SUCCESS` does not guarantee
  the operation was canceled (a race may complete it normally). With no
  matching operation in flight it returns `SQL_SUCCESS` and sends nothing; when
  the sidecar lacks `supports_cancel` and a statement request is in flight it
  returns `SQL_ERROR`/`HYC00` with no request. After cancellation the connection
  is usable for the next operation.
- While an async operation is in flight on a statement, the original function
  (poll), `SQLCompleteAsync`, `SQLCancel`/`SQLCancelHandle` on that statement,
  and the reference's allowed list are callable without `HY010`:
  `SQLGetDiagField`, `SQLGetDiagRec`, `SQLAllocHandle`, `SQLGetEnvAttr`,
  `SQLGetConnectAttr`, `SQLDataSources`, `SQLDrivers`, `SQLGetInfo`,
  `SQLGetFunctions`, and `SQLNativeSql`. The reference's own example marks
  `SQLGetInfo` on the associated connection as `HY010`; flex allows the
  host-local calls in this list (and `SQLGetInfo` for host-owned InfoTypes) and
  returns `HY010` for any call that would need the occupied data round-trip
  slot, so the single-slot serialization is never bypassed.
- Every other operation on the in-flight statement **or its connection** is
  `SQL_ERROR`/`HY010` while the operation is in flight. This includes
  `SQLGetData`, `SQLFetch` on an unrelated statement of the same connection,
  `SQLExecDirect`/`SQLPrepare`/catalog calls on another statement of that
  connection, `SQLSetStmtAttr`/`SQLGetStmtAttr`, `SQLSetConnectAttr`,
  `SQLFreeStmt`, `SQLFreeHandle` of the statement, `SQLCloseCursor`,
  `SQLDisconnect`, and `SQLTransact`/`SQLEndTran` on that connection. Calls on
  other connections in the environment are not blocked by this gate (they still
  serialize through the single data slot). This is the architect's deliberate
  stricter per-connection gate: the reference's polling page allows calls on
  other statements of the same connection (its prose says "any other
  statements" and its example runs `SQLExecDirect(hstmt2, ...)` on `hdbc1`),
  while flex returns `HY010` for them and allows only the list above.

### Mock sidecar long-running mode (coder adds; contract)

The mock sidecar needs a deterministic long-running mode for async tests; the
existing `hang`/`hang-<operation>` holds 2 s and `cancel-*` holds 750 ms, which
are timing-dependent. Required mock behavior (test infrastructure only, not
wire protocol):

- New modes `async-hold` and `async-hold-<operation>` (operation names use
  hyphens like `hang-<operation>`: `exec-direct`, `prepare`, `execute`,
  `more-results`, `fetch`, `describe-param`, and the ten catalog operations
  `get-tables`, `get-columns`, `get-primary-keys`, `get-foreign-keys`,
  `get-statistics`, `get-special-columns`, `get-procedures`,
  `get-procedure-columns`, `get-table-privileges`, `get-column-privileges`).
  `async-hold` holds every async-capable operation; `async-hold-<operation>`
  holds only that operation. Handshake, `alloc_env`, `set_env_attr`,
  `alloc_connect`, `connect`, `set_attribute`/`get_attribute`, and lifecycle
  requests are served normally.
- When the named operation arrives, the mock (a) appends
  `async-hold entered <request-name>` to `MOCK_SIDECAR_REPORT` when that
  variable is set, (b) holds the operation until the path named by
  `MOCK_SIDECAR_ASYNC_RELEASE` exists (polling at a small interval), or for
  `MOCK_SIDECAR_ASYNC_DELAY_MS` (default 500 ms) when no release path is set,
  with a 10 s safety cap, then (c) appends `async-hold released <request-name>`
  and serves the request normally. The mode advertises `supports_cancel`; a
  matching cancel during the hold follows the existing `cancel-*` behavior (the
  server SDK answers the held call with `HY008`; a non-matching cancel is
  `HY010`), and a request that is not released before the cap is still answered
  so teardown cannot hang.
- The release-file protocol lets a test wait for the entered marker, assert an
  initial `SQL_STILL_EXECUTING`, then release deterministically instead of
  racing a wall-clock sleep. The existing `cancel-exec-direct`,
  `cancel-execute`, and `cancel-fetch` modes remain valid for the async cancel
  tests; `async-hold-*` with `supports_cancel` is the preferred deterministic
  fixture. No proto change, no new request name, and no change to the default
  `ok` mode.

## Scenarios

The five explicit-descriptor scenarios below are the only captured
`ScenarioDefinition`s; they are unchanged and remain host-owned. The
forwarded-policy rows, for both statement and connection scope, the
host-owned `SQL_ATTR_MAX_ROWS`, `SQL_ATTR_KEYSET_SIZE`,
`SQL_ATTR_CONCURRENCY`, `SQL_ATTR_MAX_LENGTH`, and `SQL_ATTR_ASYNC_ENABLE`
rows, the `SQL_ASYNC_MODE` row, and the asynchronous-execution rows are
direct-FFI host/ABI scenarios with no `ScenarioDefinition`, so the mechanical
replay classification does not apply to them; they are `none`/`portable`
(host-defined) and none is pending. No baseline, `REQUIRED_SCENARIOS`,
`SUPPORTED_CALLS`, or `KNOWN_CALLS` entry changes for this slice. The phase-4
`get_info_default_async_mode` capture already expects `SQL_AM_STATEMENT` (2) in
`test-data/expected/function-baselines.json`; its scenario comment is updated
to the host-local value and it stays golden green with `match: ["return"]` (no
recapture needed).

| Scenario | Proves | Replay / portability | Test |
|---|---|---|---|
| `set_stmt_attr_app_descriptor_assignment` | An explicitly allocated descriptor assigned to both `SQL_ATTR_APP_ROW_DESC` and `SQL_ATTR_APP_PARAM_DESC` is `SQL_SUCCESS`. | flex / portable (golden) | replay |
| `set_stmt_attr_app_desc_assignment_round_trip` | The assigned explicit descriptor is returned for both attributes and its `SQL_DESC_ARRAY_SIZE` 4 reads back. | flex / portable (golden) | replay |
| `set_stmt_attr_app_desc_revert_to_implicit` | `SQL_NULL_DESC` reverts to the implicit ARD/APD; the array size 1 reads back. | flex / portable (golden) | replay |
| `set_stmt_attr_app_row_desc_implicit_apd` | The statement's own implicit APD passed as `SQL_ATTR_APP_ROW_DESC` is `HY017`. | none / dm (reference-only) | SDK + ABI |
| `free_desc_dissociates_app_descriptors` | `SQLFreeHandle(SQL_HANDLE_DESC)` dissociates and both attributes revert. | flex / portable (golden) | replay |
| `stmt_attr_forwarded_noscan_round_trip` | `NOSCAN` off/on is stored and read back through the sidecar; the report lists `request set_attribute` and `request get_attribute`. | none / portable | SDK + ABI |
| `stmt_attr_forwarded_use_bookmarks_on` | `USE_BOOKMARKS` `SQL_UB_ON`, `SQL_UB_FIXED`, and `SQL_UB_VARIABLE` are `HYC00`; `SQL_UB_OFF` stores and reads back 0; an undefined value (99) is `HY024`. | none / portable | SDK + ABI |
| `stmt_attr_forwarded_async_enable_on` | `ASYNC_ENABLE` is now host-owned: default get is 0; on stores and reads back 1; off stores and reads back 0; any other value is `HY024` and leaves the stored/effective value unchanged; no `request set_attribute`/`request get_attribute` line; output is 4 bytes (`SQLUINTEGER`). | none / portable | SDK + ABI |
| `stmt_attr_forwarded_enable_auto_ipd_on` | `ENABLE_AUTO_IPD` 1 is `HYC00`; 0 stores and reads back 0. | none / portable | SDK + ABI |
| `stmt_attr_forwarded_unsupported` | `SIMULATE_CURSOR` is `HYC00` on set and get (`MAX_LENGTH` is host-owned and removed from this forwarded error group). | none / portable | SDK + ABI |
| `stmt_attr_max_length_round_trip` | Default get is 0; any `SQLULEN` value (for example 5) stores and reads back at the 8-byte `SQLULEN` width; no `HY024` and no `01S02`, including a set while a cursor is open; changing it does not reset it across `SQLCloseCursor`/`SQLFreeStmt(SQL_CLOSE)`; null output succeeds; no report line. | none / portable | SDK + ABI |
| `stmt_attr_max_length_get_data_first_call` | With `MAX_LENGTH` N: the first `SQLGetData` for a character or binary column returns at most N source bytes (UTF-8 source text truncated to the longest valid prefix <= N; binary to N raw bytes) before conversion, `SQL_SUCCESS` with no `01004`/`01S07`, indicator = N (not the untruncated length); continuation calls read the truncated value; changing the attribute after the first call does not re-truncate that column; a new row/execute resets the first-call state; numeric/date columns are unaffected; 0 is unlimited. | none / portable | SDK + ABI |
| `stmt_attr_max_length_get_data_buffer_too_small` | When `MAX_LENGTH` cuts the source and the converted result still exceeds the application buffer, `SQLGetData` returns `SQL_SUCCESS_WITH_INFO`/`01004` for the `BufferLength` truncation and the indicator stays N; when no `MAX_LENGTH` cut happened, normal `BufferLength` truncation returns `01004` with the converted length before truncation; fixed C targets ignore `BufferLength`; `MAX_LENGTH` 0 keeps normal behavior. | none / portable | SDK + ABI |
| `stmt_attr_max_length_fetch_bind_col` | With character and binary columns bound by `SQLBindCol` and `MAX_LENGTH` N, every fetched row is cut to N source bytes before conversion: `SQLFetch`/`SQLFetchScroll` return `SQL_SUCCESS`, no `01004`/`01S07`, and the indicator is N (not the untruncated length); an indicator-only binding writes N with no data; when no `MAX_LENGTH` cut happened, a too-small character/binary buffer still returns `SQL_SUCCESS_WITH_INFO`/`01004` with the converted pre-truncation length; fixed targets ignore `BufferLength`; non-character/binary columns are unaffected; an unbound column read with `SQLGetData` gets the first-call rule. | none / portable | SDK + ABI |
| `stmt_attr_max_length_connection_scope_unknown` | `SQLSetConnectAttr`/`SQLGetConnectAttr` with `SQL_ATTR_MAX_LENGTH` (3) is `SQL_ERROR`/`HY092` as an unknown forwarded connection identifier; no report line. | none / portable | SDK + ABI |
| `stmt_attr_async_enable_inherit_and_override` | Statement and connection `ASYNC_ENABLE` are host-owned (no report line): default get is 0 at both scopes; OFF (0)/ON (1) store and read back; any other value is `HY024` leaving the value unchanged; statement get returns the statement override when set, otherwise the connection value; changing the connection is visible to a non-overridden statement and not to an overridden one; connection get works pre-connect and post-disconnect; statement get output is 4 bytes. | none / portable | SDK + ABI |
| `async_mode_info_statement` | `SQLGetInfo(SQL_ASYNC_MODE)` returns `SQL_AM_STATEMENT` (2) as a 4-byte `SQLUINTEGER` with length 4, no report line; available on an allocated-unconnected DBC; `SQL_ERROR`/`08003` after disconnect; null output guarded; negative `BufferLength` ignored for the numeric type. | none / portable | SDK + ABI |
| `async_complete_async_export_and_functions` | `SQLCompleteAsync` is exported and reported supported by `SQLGetFunctions(SQL_API_SQLCOMPLETEASYNC)` (1551) and the ODBC 3.x bitmap; null `AsyncRetCodePtr` is `SQL_ERROR` with no diagnostic; null/freed/stale/wrong-type handle or invalid `HandleType` is `SQL_INVALID_HANDLE`; a valid DBC (even with its `ASYNC_ENABLE` on) and a statement with effective async OFF are `SQL_ERROR` with no diagnostic; an async-enabled statement with no operation in progress is `SQL_NO_DATA`. | none / portable | SDK + ABI |
| `async_exec_direct_polling_completes` | With async on and `MOCK_SIDECAR_MODE=async-hold-exec-direct`, `SQLExecDirect` validates, starts the worker, and returns `SQL_STILL_EXECUTING`; repeated `SQLExecDirect` polls return `SQL_STILL_EXECUTING` until the release file exists, then return the operation's final code (for example `SQL_SUCCESS`) with the result installed and diagnostics available; the report shows one `exec_direct` request; a `SQL_SUCCESS_WITH_INFO`/`SQL_ERROR` result arrives with its SQLSTATE; a subsequent call is a new operation. | none / portable | SDK + ABI |
| `async_complete_async_polling_completes` | With async on and an in-flight `SQLExecDirect` (or `SQLPrepare`/`SQLExecute`/catalog/fetch), `SQLCompleteAsync(SQL_HANDLE_STMT, stmt, &rc)` returns `SQL_SUCCESS` with `rc = SQL_STILL_EXECUTING` while held, then `SQL_SUCCESS` with `rc` equal to the operation's final code once released; the operation's SQLSTATE/diagnostics are on the statement handle; `SQLCompleteAsync` posts no diagnostic of its own; after delivery a second `SQLCompleteAsync` is `SQL_NO_DATA`; the first delivery clears the in-flight record so the original function can start a new operation. | none / portable | SDK + ABI |
| `async_prepare_and_execute_async` | With async on, `SQLPrepare`/`SQLPrepareW` (new statement) and `SQLExecute` each return `SQL_STILL_EXECUTING` while their `prepare`/`execute` request is held, and complete via polling or `SQLCompleteAsync` with the synchronous code and installed prepared/executed state; `SQLPrepare` on an open cursor or a stale handle fails synchronously before any request; `SQLExecute` on a prepared statement re-runs asynchronously and preserves prepared state. | none / portable | SDK + ABI |
| `async_more_results_and_host_local_synchronous` | With async on, `SQLMoreResults` returns `SQL_STILL_EXECUTING` when it sends `more_results`, completes with the next result/row count or `SQL_NO_DATA`; the host-local `SQLNoData` cases (never executed, prepared-not-executed, cursor closed) return synchronously and send nothing; `SQLGetData`, `SQLDescribeCol`/`W`, `SQLColAttribute`/`W`, `SQLNumResultCols`, `SQLNumParams`, `SQLGetTypeInfo`/`W`, `SQLPutData`, and `SQLSetPos(SQL_POSITION)` return synchronously even with async on; `SQLSetPos` wire operations, `SQLBulkOperations`, and `SQLParamData` also stay synchronous in this slice (no `SQL_STILL_EXECUTING`). | none / portable | SDK + ABI |
| `async_catalog_functions_async` | With async on, each of the ten catalog functions (and representative `W` forms) returns `SQL_STILL_EXECUTING` while its held request is pending and completes with the normal columns/page or error via polling or `SQLCompleteAsync`; pre-request errors (open cursor `24000`, null required name `HY009`) return synchronously with no worker and no request; one request per call is reported. | none / portable | SDK + ABI |
| `async_fetch_page_async_and_buffered_row_sync` | With async on and a multi-page result, `SQLFetch`/`SQLFetchScroll` returns synchronously for a buffered row, for `SQL_NO_DATA`, and for pre-request state errors, and returns `SQL_STILL_EXECUTING` only when the buffered page reports `has_more` and a `fetch` request is needed; the held `fetch` completes via polling or `SQLCompleteAsync` with the next row; a held second-page fetch reports exactly one `fetch` request per page request. | none / portable | SDK + ABI |
| `async_describe_param_async` | With async on and a prepared parameterized statement, `SQLDescribeParam` returns `SQL_STILL_EXECUTING` while the held `describe_param` request is pending and completes with the parameter metadata; the pre-request `HY010` (not prepared) and `07009` (number below 1) gates stay synchronous with no request. | none / portable | SDK + ABI |
| `async_polling_ignores_arguments` | While an async operation is in flight, a repeated call to the original function with a different SQL text, null statement text, negative length, or changed arguments returns `SQL_STILL_EXECUTING` (or the final operation code), not `HY009`/`HY090` or a different operation; after completion the next call validates its arguments normally; `SQLCompleteAsync` validates only the handle type/handle and `AsyncRetCodePtr`. | none / portable | SDK + ABI |
| `async_validation_errors_return_synchronously` | With async on, pre-request validation errors (stale handle `SQL_INVALID_HANDLE`, disconnected `08003`, null text `HY009`, bad length `HY090`, open cursor `24000`, prepared gate `HY011`, parameter conversion `HYC00`/`07006`/`22018`/`22003`, data-at-execution `SQL_NEED_DATA`) return their synchronous codes immediately and start no worker; the report has no request for them; only after validation passes does a wire operation return `SQL_STILL_EXECUTING` and send one request. | none / portable | SDK + ABI |
| `async_in_flight_function_gate` | While an async operation is in flight on a statement, calls on that statement or its connection other than the original function, `SQLCompleteAsync`, `SQLCancel`/`SQLCancelHandle`, and the reference's allowed list are `SQL_ERROR`/`HY010` (for example `SQLGetData`, `SQLFetch` on another statement of the same connection, `SQLPrepare`/`SQLExecDirect`/catalog on another statement of that connection, `SQLSetStmtAttr`/`SQLGetStmtAttr`, `SQLSetConnectAttr`, `SQLFreeStmt`, `SQLCloseCursor`, `SQLDisconnect`); the allowed calls (`SQLGetDiagField`, `SQLGetDiagRec`, `SQLAllocHandle`, `SQLGetEnvAttr`, `SQLGetConnectAttr`, host-local `SQLGetInfo`, `SQLGetFunctions`, `SQLDataSources`, `SQLDrivers`, `SQLNativeSql`) succeed or, if they need the occupied data slot, return `HY010`; another connection's operations are not rejected by the gate. | none / portable | SDK + ABI |
| `async_cancel_in_flight` | With `MOCK_SIDECAR_MODE=async-hold-<operation>` (advertising `supports_cancel`) and async on, `SQLCancel` during the held operation is out of band, returns `SQL_SUCCESS`, and completes the worker with `SQL_ERROR`/`HY008`; polling or `SQLCompleteAsync` reports `SQL_ERROR`/`HY008`; the connection remains usable and executes the next statement normally; with a sidecar lacking `supports_cancel` a cancel of the in-flight statement is `SQL_ERROR`/`HYC00` with no cancel request; a cancel with no matching operation in flight is `SQL_SUCCESS` and sends nothing. | none / portable | SDK + ABI |
| `async_worker_uses_data_slot` | An async worker takes the existing per-environment data round-trip slot: while its request is held, a second connection's sidecar data request does not reach the sidecar concurrently, and a request queued behind the slot is tripped in place by cancel (`HY008`) without a frame; after release or cancel the slot is free and the next request proceeds; no wire protocol field, request name, or RPC is added. | none / portable | SDK + ABI |
| `stmt_attr_metadata_id_round_trip` | Default get is 0; set `SQL_TRUE` stores and get returns 1; set `SQL_FALSE` stores and get returns 0; the report lists `request set_attribute` and `request get_attribute`; the output is 4 bytes (`SQLUINTEGER`) and the upper 4 bytes of an `SQLULEN` buffer stay 0/unchanged. | none / portable | SDK + ABI + samples |
| `stmt_attr_metadata_id_invalid_value` | A value other than 0/1 (for example 2 or -1) is `HY024` and leaves the stored value and the effective value unchanged. | none / portable | SDK + ABI + samples |
| `stmt_attr_metadata_id_inherit_and_override` | A new statement inherits the connection value (default `SQL_FALSE`; connection `SQL_TRUE` makes the statement get return 1); a statement-level set overrides the connection (`SQL_FALSE` on a connection with `SQL_TRUE` reads 0; `SQL_TRUE` on a connection with `SQL_FALSE` reads 1); changing the connection afterwards is visible to a statement with no statement-level set and does not change an overridden statement. | none / portable | SDK + ABI + samples |
| `stmt_attr_forwarded_param_bookmark` | The eight parameter-array/bookmark-pointer attributes are `HYC00` on set and get. | none / portable | SDK + ABI |
| `stmt_attr_forwarded_invalid_discrete` | An out-of-set value for `NOSCAN`, `USE_BOOKMARKS` (an undefined value such as 99), or `ENABLE_AUTO_IPD` is `HY024` (`ASYNC_ENABLE` is host-owned and covered by its row). | none / portable | SDK + ABI |
| `stmt_attr_forwarded_unknown` | An unknown identifier is `HY092` on set and get. | none / portable | SDK + ABI |
| `stmt_attr_host_owned_sends_no_frame` | A `MAX_ROWS`, `KEYSET_SIZE`, `QUERY_TIMEOUT`, `MAX_LENGTH`, or `ASYNC_ENABLE` set/get adds no report line. | none / portable | SDK |
| `stmt_attr_max_rows_substitution_lifetime` | A set while a cursor is open is `SQL_SUCCESS_WITH_INFO`/`01S02`; get reports the effective limit the cursor was installed with; `SQLCloseCursor` and separately `SQLFreeStmt(SQL_CLOSE)` restore the requested value; the next execute installs it. | none / portable | SDK + ABI |
| `stmt_attr_keyset_size_substitution_lifetime` | A positive set is `SQL_SUCCESS_WITH_INFO`/`01S02` and reads back the substituted 0; closing the cursor restores the requested positive value; the next execute re-applies 0; a negative value is `HY024`. | none / portable | SDK + ABI |
| `stmt_attr_concurrency_substitution_order` | `VALUES`, `ROWVER`, and `LOCK` each return `SQL_SUCCESS_WITH_INFO`/`01S02` and read back `SQL_CONCUR_READ_ONLY`; `READ_ONLY` returns `SQL_SUCCESS` and reads back read-only; closing the cursor restores the requested value. | none / portable | SDK + ABI |
| `stmt_attr_sidecar_failure_set` | With `MOCK_SIDECAR_MODE=set-attribute-fail`, a host-legal `NOSCAN` on set returns the mock's `SQL_ERROR`/SQLSTATE and message. | none / portable | SDK |
| `stmt_attr_sidecar_failure_get` | With `MOCK_SIDECAR_MODE=get-attribute-fail`, a `NOSCAN` get returns the mock's `SQL_ERROR`/SQLSTATE and message. | none / portable | SDK |
| `stmt_attr_transport_failure` | A sidecar that dies during a forwarded attribute call is `SQL_ERROR`/`08S01` and shuts the sidecar down. | none / portable | SDK |

### Connection scope

| Scenario | Proves | Replay / portability | Test |
|---|---|---|---|
| `connect_attr_forwarded_access_mode` | Default `READ_WRITE`; `READ_ONLY` stores and reads back through the sidecar; 99 is `HY024`. The report lists `request set_attribute`/`request get_attribute`. | none / portable | SDK + ABI + samples |
| `connect_attr_forwarded_timeouts` | `LOGIN_TIMEOUT` and `CONNECTION_TIMEOUT` store and read back; a negative value is `HY024` and leaves the prior stored value unchanged. | none / portable | SDK + ABI + samples |
| `connect_attr_forwarded_packet_size` | A pre-connect value stores and reads back; a post-connect set is `HY011`, sends no frame, and leaves the value unchanged. | none / portable | SDK + ABI |
| `connect_attr_forwarded_quiet_mode` | A pointer-width value round-trips and `BufferLength` is ignored on get. | none / portable | SDK + ABI |
| `connect_attr_forwarded_catalog` | Set/get `CURRENT_CATALOG` text through the sidecar (report lines); unset get is `SQL_NO_DATA`; null `HY009`; a bad application length `HY090`; an empty string stores and reads back length 0; truncation `01004`; a set with a pending result is host `24000` with no frame. | none / portable | SDK + ABI |
| `connect_attr_forwarded_autocommit` | `SQL_AUTOCOMMIT_ON` stores and reads back; off is `HYC00`; an undefined value is `HY024`. | none / portable | SDK + ABI |
| `connect_attr_forwarded_txn_isolation` | `SQL_TXN_READ_COMMITTED` stores and reads back; the other defined levels are `HYC00`; an undefined value is `HY024`. | none / portable | SDK + ABI |
| `connect_attr_forwarded_async_enable` | `ASYNC_ENABLE` is now host-owned at connection scope: default get 0; off stores and reads back 0; on stores and reads back 1; an undefined value (for example 2 or -1) is `HY024` and leaves the stored value unchanged; no report line; 4-byte output; works before connect and after disconnect. | none / portable | SDK + ABI |
| `connect_attr_forwarded_disconnect_behavior` | `SQL_DRIVER_NOPROMPT` stores and reads back; the other defined modes are `HYC00`; an undefined value is `HY024`. | none / portable | SDK + ABI |
| `connect_attr_forwarded_auto_ipd` | Set is `HY092` (read-only); get is 0. | none / portable | SDK + ABI + samples |
| `connect_attr_forwarded_unsupported` | The seven trace/trace-file/translation/cursor-library/enlistment ids are `HYC00` on set and get. | none / portable | SDK + ABI |
| `connect_attr_metadata_id_round_trip` | Default get is `SQL_FALSE` (0); set `SQL_TRUE` stores and get returns 1; set `SQL_FALSE` stores and get returns 0; the value persists before connect and after disconnect; values persist independently per connection; the report lists `request set_attribute` and `request get_attribute`; the output is 4 bytes (`SQLUINTEGER`). | none / portable | SDK + ABI + samples |
| `connect_attr_metadata_id_invalid_value` | A value other than 0/1 (for example 2 or -1) is `HY024` and leaves the stored connection value unchanged. | none / portable | SDK + ABI + samples |
| `connect_attr_forwarded_unknown` | An unknown identifier, `SQL_ATTR_QUERY_TIMEOUT` (0), and the other ODBC 2.x statement ids at connection scope are `HY092` on set and get. | none / portable | SDK + ABI |
| `connect_attr_connection_dead_host_owned` | Get is `SQL_CD_FALSE` while connected and `SQL_CD_TRUE` on an allocated-but-unconnected DBC and after disconnect; set is `HY092`; neither adds a report line. | none / portable | SDK + ABI |
| `connect_attr_forwarded_before_connect_and_after_disconnect` | Forwarded values set on the allocated DBC before `SQLDriverConnect` read back after `SQLDisconnect`; a second connection has an independent store. | none / portable | SDK + ABI |
| `connect_attr_sidecar_failure_set` | With `MOCK_SIDECAR_MODE=set-attribute-fail`, a host-legal forwarded connection set returns the mock's `SQL_ERROR`/SQLSTATE and message, proving the host maps the reply. | none / portable | SDK |
| `connect_attr_sidecar_failure_get` | With `MOCK_SIDECAR_MODE=get-attribute-fail`, a host-legal forwarded connection get returns the mock's `SQL_ERROR`/SQLSTATE and message. | none / portable | SDK |
| `connect_attr_transport_failure` | A sidecar that dies during a forwarded connection attribute call is `SQL_ERROR`/`08S01` and shuts the sidecar down. | none / portable | SDK |
| `connect_attr_invalid_handles` | Null, wrong-type, freed, and stale DBC handles are `SQL_INVALID_HANDLE` with no diagnostic. | none / dm (reference-only; the DM also screens invalid handles) | SDK + ABI |

In the connection-scope table, `samples` means the per-sample connection-policy
unit tests — `samples/rust-sample/src/controller/connection_handler.rs`
`#[cfg(test)]` and
`samples/java-sample/src/test/java/dev/flexconnect/odbc/controller/ConnectionPolicyTest.java`
— not the cross-implementation harness, whose lifecycle and replay scenarios
call no connection-attribute entrypoint. The reduced C# starter answers every
forwarded attribute with `HYC00`, covered by
`samples/csharp-sample/test/Backend/CsvBackendTests.cs::ForwardedAttributesAreHyc00`.
For `SQL_ATTR_METADATA_ID`, the Java sample is a full backend (`samples` includes
its `AttributePolicyTest`, `ConnectionPolicyTest`, and catalog tests); the Rust
and C# starters keep their ADR 0015 `HYC00` gap.

### Catalog functions (SQL_ATTR_METADATA_ID)

These scenarios are direct-FFI/SDK + mock + Java-sample scenarios (no SQL
Server capture, no `ScenarioDefinition`): `none / portable`. With effective
`SQL_TRUE`, "matches" means the fixture's existing catalog rows are returned for
the case-folded/trailing-space/quoted identifier, and `%`/`_` stay literal; with
effective `SQL_FALSE` the same inputs keep the pattern/ordinary rules each
catalog spec already states. "Null identifier" means a null pointer for any
identifier argument other than the required table names (which are `HY009` in
both modes); the sidecar returns `HY009`, not the host.

| Scenario | Proves | Replay / portability | Test |
|---|---|---|---|
| `tables_metadata_id_true_identifier_semantics` | `SQLTables` under `SQL_TRUE`: uppercase, mixed-case, and trailing-space CatalogName/SchemaName/TableName match the fixture rows case-insensitively; a `"`-delimited literal matches case-sensitively; `%`/`_` in TableName are literal (no wildcard rows); `SQL_FALSE` keeps the pattern and case-sensitive rules. | none / portable | SDK + ABI + samples |
| `tables_metadata_id_true_null_identifiers` | `SQLTables` under `SQL_TRUE`: null CatalogName (`SQL_CATALOG_NAME` returns `"Y"`), null SchemaName, or null TableName is `HY009`; a null `TableType` remains unconstrained and succeeds; under `SQL_FALSE` all three null names remain unconstrained. | none / portable | SDK + ABI + samples |
| `tables_metadata_id_true_table_type_unaffected` | `SQLTables` under `SQL_TRUE`: `TableType` `"TABLE"`, null, and `SQL_ALL_TABLE_TYPES` filter the same rows as under `SQL_FALSE`; `TableType` is a value list, not identifier text. | none / portable | SDK + ABI + samples |
| `tables_metadata_id_true_all_catalogs_literal` | Documented resolution: `SQLTables("%", "", "")` under `SQL_TRUE` treats `%` as a literal catalog identifier and returns `SQL_SUCCESS` with zero rows instead of the `SQL_ALL_CATALOGS` enumeration; the same call under `SQL_FALSE` still enumerates catalogs. | none / portable | SDK + ABI + samples |
| `tables_metadata_id_schema_enumeration_false_only` | The sample Power BI schema-level enumeration (`(catalog, "", "")`) applies under `SQL_FALSE`; under `SQL_TRUE` the empty schema/table are empty identifiers and return zero rows. | none / portable | SDK + samples |
| `columns_metadata_id_true_identifier_semantics` | `SQLColumns` under `SQL_TRUE`: all four names fold/case-insensitive/trailing-space/quoted-literal and `%`/`_` are literal in SchemaName/TableName/ColumnName; `SQL_FALSE` keeps CatalogName literal and the other three patterns. | none / portable | SDK + ABI + samples |
| `columns_metadata_id_true_null_identifiers` | `SQLColumns` under `SQL_TRUE`: a null CatalogName, SchemaName, TableName, or ColumnName is `HY009`; under `SQL_FALSE` all four null filters are unconstrained. | none / portable | SDK + ABI + samples |
| `primary_keys_metadata_id_true_identifier_semantics` | `SQLPrimaryKeys` under `SQL_TRUE`: all three names fold/case-insensitive/trailing-space/quoted-literal and `%`/`_` are literal; `SQL_FALSE` keeps its literal case-sensitive behavior. | none / portable | SDK + ABI + samples |
| `primary_keys_metadata_id_true_null_identifiers` | `SQLPrimaryKeys` under `SQL_TRUE`: null CatalogName or SchemaName is `HY009`; null TableName stays `HY009` in both modes; under `SQL_FALSE` null CatalogName/SchemaName remain unconstrained. | none / portable | SDK + ABI + samples |
| `foreign_keys_metadata_id_true_identifier_semantics` | `SQLForeignKeys` under `SQL_TRUE`: all six names fold/case-insensitive/trailing-space/quoted-literal and `%`/`_` are literal; `SQL_FALSE` keeps all six literal and case-sensitive. | none / portable | SDK + ABI + samples |
| `foreign_keys_metadata_id_true_null_identifiers` | `SQLForeignKeys` under `SQL_TRUE`: a null in any of the six identifier arguments (including either table name) is `HY009`; under `SQL_FALSE` a single null table name keeps its mode-selector meaning and both null is `HY009`. | none / portable | SDK + ABI + samples |
| `statistics_metadata_id_true_identifier_semantics` | `SQLStatistics` under `SQL_TRUE`: all three names fold/case-insensitive/trailing-space/quoted-literal and `%`/`_` are literal; `SQL_FALSE` keeps the literal rules. | none / portable | SDK + ABI + samples |
| `statistics_metadata_id_true_null_identifiers` | `SQLStatistics` under `SQL_TRUE`: null CatalogName or SchemaName is `HY009`; null TableName stays `HY009` in both modes. | none / portable | SDK + ABI + samples |
| `special_columns_metadata_id_true_identifier_semantics` | `SQLSpecialColumns` under `SQL_TRUE`: all three names fold/case-insensitive/trailing-space/quoted-literal and `%`/`_` are literal; `SQL_FALSE` keeps the literal rules; `IdentifierType`/`Scope`/`Nullable` are unaffected. | none / portable | SDK + ABI + samples |
| `special_columns_metadata_id_true_null_identifiers` | `SQLSpecialColumns` under `SQL_TRUE`: null CatalogName or SchemaName is `HY009`; null TableName stays `HY009` in both modes; an invalid `IdentifierType` is still `HY097`. | none / portable | SDK + ABI + samples |
| `procedures_metadata_id_true_identifier_semantics` | `SQLProcedures` under `SQL_TRUE`: all three names fold/case-insensitive/trailing-space/quoted-literal and `%`/`_` are literal in SchemaName/ProcName; `SQL_FALSE` keeps CatalogName ordinary and the other two patterns. | none / portable | SDK + ABI + samples |
| `procedures_metadata_id_true_null_identifiers` | `SQLProcedures` under `SQL_TRUE`: null CatalogName, SchemaName, or ProcName is `HY009`; under `SQL_FALSE` all three are unconstrained. | none / portable | SDK + ABI + samples |
| `procedure_columns_metadata_id_true_identifier_semantics` | `SQLProcedureColumns` under `SQL_TRUE`: all four names fold/case-insensitive/trailing-space/quoted-literal and `%`/`_` are literal; `SQL_FALSE` keeps CatalogName ordinary and the other three patterns. | none / portable | SDK + ABI + samples |
| `procedure_columns_metadata_id_true_null_identifiers` | `SQLProcedureColumns` under `SQL_TRUE`: a null in any of the four names is `HY009`; under `SQL_FALSE` all four are unconstrained. | none / portable | SDK + ABI + samples |
| `table_privileges_metadata_id_true_identifier_semantics` | `SQLTablePrivileges` under `SQL_TRUE`: all three names fold/case-insensitive/trailing-space/quoted-literal and `%`/`_` are literal; `SQL_FALSE` keeps CatalogName ordinary and the other two patterns. | none / portable | SDK + ABI + samples |
| `table_privileges_metadata_id_true_null_identifiers` | `SQLTablePrivileges` under `SQL_TRUE`: null CatalogName, SchemaName, or TableName is `HY009`; under `SQL_FALSE` all three are unconstrained. | none / portable | SDK + ABI + samples |
| `column_privileges_metadata_id_true_identifier_semantics` | `SQLColumnPrivileges` under `SQL_TRUE`: all four names fold/case-insensitive/trailing-space/quoted-literal and `%`/`_` are literal in ColumnName; `SQL_FALSE` keeps CatalogName/SchemaName/TableName ordinary and ColumnName a pattern. | none / portable | SDK + ABI + samples |
| `column_privileges_metadata_id_true_null_identifiers` | `SQLColumnPrivileges` under `SQL_TRUE`: null CatalogName, SchemaName, or ColumnName is `HY009`; null TableName stays `HY009` in both modes. | none / portable | SDK + ABI + samples |
| `metadata_id_scope_inherit_and_override_in_catalog` | A catalog call uses the connection-level `SQL_TRUE` on a statement that has no statement-level set; a statement-level `SQL_FALSE` overrides it and returns the `SQL_FALSE` pattern rows; a statement-level `SQL_TRUE` overrides a `SQL_FALSE` connection; changing the connection does not change an overridden statement. | none / portable | SDK + ABI + samples |
| `wide_metadata_id_true_identifier_semantics` | Representative wide forms (`SQLTablesW`, `SQLColumnsW`, `SQLPrimaryKeysW`) under `SQL_TRUE`: UTF-16LE identifiers use the same sidecar folding/quoted/`%`-literal rules and null identifier `HY009`; the host does not normalize wide text. | none / portable | ABI + samples |
| `java_catalog_identity_reconciled_true` | The Java sample's `SQLStatistics`, `SQLSpecialColumns`, `SQLTablePrivileges`, and `SQLColumnPrivileges` under `SQL_TRUE` match catalog `flex_odbc_test` and schema `dbo` through `TableCatalog.identifierMatches` (case-insensitive/trailing-space, quoted literal, `%`/`_` literal, empty identifier matches only the empty name), keep the mock's row values, keep `SQL_FALSE` unchanged, and the full backend returns `HY009` for null identifier arguments. | n/a (Java JUnit; not replay) | `CatalogIdentityTest` + `CatalogMetadataIdTest` (phase-0 spec scenarios 32-38) |

## Expected outcomes

| Call | Return | SQLSTATE | Match |
|---|---|---|---|
| `SQLSetStmtAttr(APP_ROW_DESC, explicit desc)` | `SQL_SUCCESS` | — | return, sql_state |
| `SQLGetStmtAttr(APP_ROW_DESC)` after assignment | `SQL_SUCCESS` | — | return; handle non-null |
| `SQLGetDescField(returned ARD, SQL_DESC_ARRAY_SIZE)` | `SQL_SUCCESS` | — | return, result = 4 |
| `SQLSetStmtAttr(APP_PARAM_DESC, explicit desc)` | `SQL_SUCCESS` | — | return, sql_state |
| `SQLGetDescField(returned APD, SQL_DESC_ARRAY_SIZE)` | `SQL_SUCCESS` | — | return, result = 4 |
| `SQLSetStmtAttr(APP_ROW_DESC, SQL_NULL_DESC)` | `SQL_SUCCESS` | — | return, sql_state |
| `SQLGetDescField(reverted ARD, SQL_DESC_ARRAY_SIZE)` | `SQL_SUCCESS` | — | return, result = 1 |
| `SQLSetStmtAttr(APP_ROW_DESC, implicit APD)` | `SQL_ERROR` | `HY017` | return, sql_state |
| `SQLSetStmtAttr(APP_ROW_DESC, explicit desc from another connection)` | `SQL_ERROR` | `HY024` | return, sql_state (reference-derived; no capture) |
| `SQLSetStmtAttr(IMP_ROW_DESC / IMP_PARAM_DESC, any value)` | `SQL_ERROR` | `HY017` | return, sql_state |
| `SQLFreeHandle(SQL_HANDLE_DESC, associated desc)` | `SQL_SUCCESS` | — | return |
| `SQLGetDescField(reverted ARD/APD, SQL_DESC_ARRAY_SIZE)` | `SQL_SUCCESS` | — | return, result = 1 |
| `SQLGetStmtAttr(CONCURRENCY)` (default) | `SQL_SUCCESS` | — | return, value `SQL_CONCUR_READ_ONLY` |
| `SQLSetStmtAttr(CONCURRENCY, SQL_CONCUR_VALUES)` | `SQL_SUCCESS_WITH_INFO` | `01S02` | return, sql_state; get reads back `SQL_CONCUR_READ_ONLY` |
| `SQLSetStmtAttr(CONCURRENCY, SQL_CONCUR_ROWVER)` | `SQL_SUCCESS_WITH_INFO` | `01S02` | return, sql_state; get reads back `SQL_CONCUR_READ_ONLY` |
| `SQLSetStmtAttr(CONCURRENCY, SQL_CONCUR_LOCK)` | `SQL_SUCCESS_WITH_INFO` | `01S02` | return, sql_state; get reads back `SQL_CONCUR_READ_ONLY` |
| `SQLSetStmtAttr(CONCURRENCY, SQL_CONCUR_READ_ONLY)` | `SQL_SUCCESS` | — | return; no diagnostic; get reads back `SQL_CONCUR_READ_ONLY` |
| `SQLGetStmtAttr(CONCURRENCY)` after a substituted set and cursor close | `SQL_SUCCESS` | — | return; value is the requested concurrency (restored) |
| `SQLSetStmtAttr(NOSCAN, ON)` | `SQL_SUCCESS` | — | return; report has `request set_attribute` |
| `SQLGetStmtAttr(NOSCAN)` | `SQL_SUCCESS` | — | return, value 1; report has `request get_attribute` |
| `SQLSetStmtAttr(USE_BOOKMARKS, SQL_UB_ON / SQL_UB_FIXED / SQL_UB_VARIABLE)` | `SQL_ERROR` | `HYC00` | return, sql_state |
| `SQLGetStmtAttr(USE_BOOKMARKS)` after `SQL_UB_OFF` | `SQL_SUCCESS` | — | return, value 0 |
| `SQLSetStmtAttr(USE_BOOKMARKS, 99)` (undefined value) | `SQL_ERROR` | `HY024` | return, sql_state |
| `SQLSetStmtAttr(ASYNC_ENABLE, SQL_ASYNC_ENABLE_ON)` / get | `SQL_SUCCESS` | — | return, value 1 at 4 bytes; no report line |
| `SQLGetStmtAttr(ASYNC_ENABLE)` (default) | `SQL_SUCCESS` | — | return, value 0; no report line |
| `SQLSetStmtAttr(ASYNC_ENABLE, 2 / -1)` | `SQL_ERROR` | `HY024` | return, sql_state; stored/effective value unchanged |
| `SQLGetStmtAttr(ASYNC_ENABLE)` with connection ON, no statement set | `SQL_SUCCESS` | — | return, effective value 1 |
| `SQLGetStmtAttr(ASYNC_ENABLE)` with statement OFF over connection ON | `SQL_SUCCESS` | — | return, effective value 0 (override) |
| `SQLSetStmtAttr(MAX_LENGTH, 5)` / get | `SQL_SUCCESS` | — | return, value 5 at `SQLULEN` 8-byte width; no report line; no `01S02` while cursor open |
| `SQLGetStmtAttr(MAX_LENGTH)` (default) | `SQL_SUCCESS` | — | return, value 0 |
| `SQLSetStmtAttr(MAX_LENGTH, -1)` | `SQL_SUCCESS` | — | return, stored value; no substitution/`HY024` (driver defines no bounds) |
| `SQLGetData` first call, char/binary source, `MAX_LENGTH` N, buffer fits | `SQL_SUCCESS` | — | source cut to N UTF-8/binary bytes before conversion; no `01004`/`01S07`; indicator = N |
| `SQLGetData` first call, `MAX_LENGTH` N, converted output larger than buffer | `SQL_SUCCESS_WITH_INFO` | `01004` | BufferLength truncation; indicator = N (per step 7) |
| `SQLGetData`, no `MAX_LENGTH` cut, buffer too small | `SQL_SUCCESS_WITH_INFO` | `01004` | indicator = converted length before BufferLength truncation |
| `SQLBindCol` + `SQLFetch`, char/binary source, `MAX_LENGTH` N, buffer fits | `SQL_SUCCESS` | — | source cut to N before conversion; no `01004`/`01S07`; indicator = N; applies to each row |
| `SQLBindCol` + `SQLFetch`, `MAX_LENGTH` N, buffer too small | `SQL_SUCCESS_WITH_INFO` | `01004` | BufferLength truncation; indicator = N |
| `SQLBindCol` + `SQLFetch`, no `MAX_LENGTH` cut, buffer too small | `SQL_SUCCESS_WITH_INFO` | `01004` | indicator = converted length before BufferLength truncation |
| `SQLSetConnectAttr(MAX_LENGTH, any)` / `SQLGetConnectAttr(MAX_LENGTH)` | `SQL_ERROR` | `HY092` | return, sql_state; no report line |
| `SQLSetStmtAttr(KEYSET_SIZE, 0)` and get | `SQL_SUCCESS` | — | return, value 0; no report line |
| `SQLSetStmtAttr(KEYSET_SIZE, 5)` | `SQL_SUCCESS_WITH_INFO` | `01S02` | return, sql_state; get reads back 0; no report line |
| `SQLGetStmtAttr(KEYSET_SIZE)` after the cursor closes | `SQL_SUCCESS` | — | value 5 (requested restored) |
| `SQLGetStmtAttr(KEYSET_SIZE)` after a re-execute | `SQL_SUCCESS` | — | value 0 (substitute re-applied) |
| `SQLSetStmtAttr(KEYSET_SIZE, -1)` | `SQL_ERROR` | `HY024` | return, sql_state; stored value unchanged |
| `SQLSetStmtAttr(ENABLE_AUTO_IPD, 1)` | `SQL_ERROR` | `HYC00` | return, sql_state |
| `SQLGetStmtAttr(ENABLE_AUTO_IPD)` | `SQL_SUCCESS` | — | return, value 0 |
| `SQLSetStmtAttr(SIMULATE_CURSOR, any)` | `SQL_ERROR` | `HYC00` | return, sql_state |
| `SQLGetStmtAttr(SIMULATE_CURSOR)` | `SQL_ERROR` | `HYC00` | return, sql_state |
| `SQLGetInfo(SQL_ASYNC_MODE)` (connected/allocated-unconnected) | `SQL_SUCCESS` | — | return, value 2 (`SQL_AM_STATEMENT`), string length 4; no report line |
| `SQLGetInfo(SQL_ASYNC_MODE)` after disconnect | `SQL_ERROR` | `08003` | return, sql_state |
| `SQLCompleteAsync` export and `SQLGetFunctions(1551)` | `SQL_SUCCESS` | — | exported; individual id `SQL_TRUE`; ODBC3 bitmap bit set; ODBC2 array id not representable |
| `SQLCompleteAsync` with null `AsyncRetCodePtr` | `SQL_ERROR` | — | return; no diagnostic |
| `SQLCompleteAsync` invalid/null/freed/wrong-type handle or bad `HandleType` | `SQL_INVALID_HANDLE` | — | return; no diagnostic |
| `SQLCompleteAsync` valid DBC or async-OFF statement | `SQL_ERROR` | — | return; no diagnostic |
| `SQLCompleteAsync` async ON, no operation in progress | `SQL_NO_DATA` | — | return; no diagnostic |
| async `SQLExecDirect` / `SQLPrepare` / `SQLExecute` / `SQLMoreResults` / catalog / `SQLFetch` page / `SQLDescribeParam` initial call | `SQL_STILL_EXECUTING` | — | return; one request starts on the worker; pre-request validation returns synchronously |
| async operation polled via original function while held | `SQL_STILL_EXECUTING` | — | repeated call returns `SQL_STILL_EXECUTING`; arguments ignored after handle check |
| async operation polled via original function after release | operation code | operation state | final return (`SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_NO_DATA`, `SQL_ERROR`/SQLSTATE, `SQL_NEED_DATA`, `HY008`); result installed |
| async operation polled via `SQLCompleteAsync` while held | `SQL_SUCCESS` | — | `*AsyncRetCodePtr = SQL_STILL_EXECUTING` (2); no `SQLCompleteAsync` diagnostic |
| async operation polled via `SQLCompleteAsync` after release | `SQL_SUCCESS` | — | `*AsyncRetCodePtr = operation's final return code`; operation diagnostics on stmt; in-flight record cleared; next `SQLCompleteAsync` is `SQL_NO_DATA` |
| host-local functions with async ON (`SQLGetData`, `SQLDescribeCol`, `SQLColAttribute`, `SQLNumResultCols`, `SQLNumParams`, `SQLGetTypeInfo`, `SQLPutData`, `SQLSetPos(SQL_POSITION)`) | synchronous code | — | never `SQL_STILL_EXECUTING` |
| `SQLSetPos` wire ops / `SQLBulkOperations` / `SQLParamData` with async ON | synchronous code | — | execute synchronously in this slice; never `SQL_STILL_EXECUTING` |
| `SQLMoreResults` host-local no-data, buffered-row `SQLFetch`, fetch `SQL_NO_DATA` with async ON | synchronous code | — | return synchronously; no request |
| async pre-request validation error (handle/`08003`/`HY009`/`HY090`/`24000`/`HY011`/conversion/`SQL_NEED_DATA`) | synchronous error | synchronous SQLSTATE | returns immediately; no worker or request |
| async operation in flight, other statement/connection call not in allowed list | `SQL_ERROR` | `HY010` | return, sql_state |
| async operation in flight, allowed host-local call (`SQLGetDiagRec`/`SQLGetDiagField`, `SQLGetEnvAttr`, `SQLGetConnectAttr`, host-local `SQLGetInfo`, `SQLGetFunctions`, `SQLAllocHandle`, `SQLDataSources`, `SQLDrivers`, `SQLNativeSql`) | synchronous code | — | succeeds (or `HY010` only if it needs the occupied data slot) |
| `SQLCancel` while async operation in flight (supports_cancel) | `SQL_SUCCESS` | — | worker completes `SQL_ERROR`/`HY008`; poll/`SQLCompleteAsync` reports `HY008`; connection usable afterwards |
| `SQLCancel` while async operation in flight, sidecar lacks supports_cancel | `SQL_ERROR` | `HYC00` | return, sql_state; no cancel request |
| `SQLCancel` with no matching async operation in flight | `SQL_SUCCESS` | — | return; no request |
| `SQLGetStmtAttr(METADATA_ID)` (default) | `SQL_SUCCESS` | — | return, value 0; report has `request get_attribute` |
| `SQLSetStmtAttr(METADATA_ID, SQL_TRUE)` / `SQLGetStmtAttr(METADATA_ID)` | `SQL_SUCCESS` | — | return, value 1; report has `request set_attribute` and `request get_attribute` |
| `SQLSetStmtAttr(METADATA_ID, 2 / -1)` | `SQL_ERROR` | `HY024` | return, sql_state; stored value and get unchanged |
| `SQLGetStmtAttr(METADATA_ID)` with connection `SQL_TRUE`, no statement set | `SQL_SUCCESS` | — | return, effective value 1 |
| `SQLGetStmtAttr(METADATA_ID)` after statement `SQL_FALSE` over connection `SQL_TRUE` | `SQL_SUCCESS` | — | return, effective value 0 |
| `SQLGetStmtAttr(METADATA_ID)` after statement `SQL_TRUE` over connection `SQL_FALSE` | `SQL_SUCCESS` | — | return, effective value 1 |
| `SQLSetStmtAttr(param/bookmark attribute, any)` | `SQL_ERROR` | `HYC00` | return, sql_state |
| `SQLGetStmtAttr(param/bookmark attribute)` | `SQL_ERROR` | `HYC00` | return, sql_state |
| `SQLSetStmtAttr(NOSCAN, 2)` (invalid discrete value) | `SQL_ERROR` | `HY024` | return, sql_state |
| `SQLSetStmtAttr(unknown)` / `SQLGetStmtAttr(unknown)` | `SQL_ERROR` | `HY092` | return, sql_state |
| `SQLSetStmtAttr(MAX_ROWS, 3)` with no cursor open and get | `SQL_SUCCESS` | — | return, value 3; no report line |
| `SQLSetStmtAttr(MAX_ROWS, 5)` with the cursor open (installed at 3) | `SQL_SUCCESS_WITH_INFO` | `01S02` | return, sql_state; get reads back the effective limit 3 |
| `SQLGetStmtAttr(MAX_ROWS)` after `SQLCloseCursor` / `SQLFreeStmt(SQL_CLOSE)` | `SQL_SUCCESS` | — | value 5 (requested restored) |
| `SQLGetStmtAttr(MAX_ROWS)` after a re-execute | `SQL_SUCCESS` | — | value 5; the cursor caps at 5 rows |
| `SQLSetStmtAttr(QUERY_TIMEOUT, 5)` and get | `SQL_SUCCESS` | — | return, value 5; no report line |
| mock `set-attribute-fail`, `SQLSetStmtAttr(NOSCAN, ON)` | `SQL_ERROR` | `HY000` (mock `MOCK_SIDECAR_SQLSTATE`) | return, sql_state, mock message |
| mock `get-attribute-fail`, `SQLGetStmtAttr(NOSCAN)` | `SQL_ERROR` | `HY000` | return, sql_state, mock message |
| forwarded call after the sidecar exits | `SQL_ERROR` | `08S01` | return, sql_state |
| `SQL_TRUE` + catalog call with uppercase/trailing-space/quoted identifier | `SQL_SUCCESS` | — | the same fixture rows as the base case (nondelimited case-insensitive; delimited literal) |
| `SQL_TRUE` + catalog pattern text (`%`/`_`) in an identifier argument | `SQL_SUCCESS` | — | zero rows for `%`/`_` when no fixture name contains it; literal match when one does |
| `SQL_FALSE` + the same pattern/uppercase inputs | `SQL_SUCCESS` | — | the existing pattern/ordinary rows (case-sensitive literal; `%`/`_` wildcards) |
| `SQL_TRUE` + null identifier argument (every identifier, `CatalogName` via `SQL_CATALOG_NAME`=`"Y"`) | `SQL_ERROR` | `HY009` | return, sql_state (sidecar) |
| `SQL_TRUE` + null required table name (`PrimaryKeys`/`Statistics`/`SpecialColumns`/`ColumnPrivileges` `TableName`; `ForeignKeys` either/both table) | `SQL_ERROR` | `HY009` | return, sql_state |
| `SQL_TRUE` + null `TableType` in `SQLTables` | `SQL_SUCCESS` | — | unconstrained table-type rows (value list unaffected) |
| `SQL_TRUE` + `SQLTables("%", "", "")` | `SQL_SUCCESS` | — | zero rows (literal `%`; documented resolution), not the catalog enumeration |
| `SQL_FALSE` + `SQLTables("%", "", "")` | `SQL_SUCCESS` | — | the `SQL_ALL_CATALOGS` catalog enumeration rows |
| connection `SQL_TRUE` + statement with no override catalog call | `SQL_SUCCESS` | — | `SQL_TRUE` identifier rows |
| connection `SQL_TRUE` + statement `SQL_FALSE` catalog call | `SQL_SUCCESS` | — | `SQL_FALSE` pattern/ordinary rows |
| `SQLGetConnectAttr(ACCESS_MODE)` (default) | `SQL_SUCCESS` | — | return, value `SQL_MODE_READ_WRITE` |
| `SQLSetConnectAttr(ACCESS_MODE, SQL_MODE_READ_ONLY)` and get | `SQL_SUCCESS` | — | return, value 1; report has `request set_attribute` and `request get_attribute` |
| `SQLSetConnectAttr(ACCESS_MODE, 99)` | `SQL_ERROR` | `HY024` | return, sql_state |
| `SQLSetConnectAttr(LOGIN_TIMEOUT, 30)` and get | `SQL_SUCCESS` | — | return, value 30 |
| `SQLSetConnectAttr(CONNECTION_TIMEOUT, -1)` | `SQL_ERROR` | `HY024` | return, sql_state; prior stored value unchanged (the host deadline mirror is not observable) |
| `SQLSetConnectAttr(PACKET_SIZE, 4096)` pre-connect and get | `SQL_SUCCESS` | — | return, value 4096 |
| `SQLSetConnectAttr(PACKET_SIZE, 8192)` connected | `SQL_ERROR` | `HY011` | return, sql_state; no report line; value stays 4096 |
| `SQLSetConnectAttr(QUIET_MODE, 0x1234)` and get | `SQL_SUCCESS` | — | return; `SQLPOINTER` 0x1234; `BufferLength` ignored |
| `SQLGetConnectAttr(CURRENT_CATALOG)` unset | `SQL_NO_DATA` | — | return; nothing written |
| `SQLSetConnectAttr(CURRENT_CATALOG, "sales", SQL_NTS)` and get | `SQL_SUCCESS` | — | return; `"sales"`, length 5; report lines |
| `SQLSetConnectAttr(CURRENT_CATALOG, null)` | `SQL_ERROR` | `HY009` | return, sql_state |
| `SQLSetConnectAttr(CURRENT_CATALOG, "x", -5)` | `SQL_ERROR` | `HY090` | return, sql_state; no report line |
| `SQLSetConnectAttr(CURRENT_CATALOG, "", 0)` and get | `SQL_SUCCESS` | — | return; empty text, length 0 |
| `SQLGetConnectAttr(CURRENT_CATALOG)` with `BufferLength` 4 after `"sales"` | `SQL_SUCCESS_WITH_INFO` | `01004` | `"sal"`, length 5 |
| `SQLSetConnectAttr(CURRENT_CATALOG)` with a pending result | `SQL_ERROR` | `24000` | return, sql_state; no report line |
| `SQLSetConnectAttr(AUTOCOMMIT, SQL_AUTOCOMMIT_OFF)` | `SQL_ERROR` | `HYC00` | return, sql_state |
| `SQLSetConnectAttr(AUTOCOMMIT, 99)` | `SQL_ERROR` | `HY024` | return, sql_state |
| `SQLSetConnectAttr(TXN_ISOLATION, SQL_TXN_SERIALIZABLE)` | `SQL_ERROR` | `HYC00` | return, sql_state |
| `SQLSetConnectAttr(ASYNC_ENABLE, SQL_ASYNC_ENABLE_ON)` / get | `SQL_SUCCESS` | — | return, value 1 at 4 bytes; no report line |
| `SQLGetConnectAttr(ASYNC_ENABLE)` (default) | `SQL_SUCCESS` | — | return, value 0; no report line |
| `SQLSetConnectAttr(ASYNC_ENABLE, 2 / -1)` | `SQL_ERROR` | `HY024` | return, sql_state; stored value unchanged |
| `SQLSetConnectAttr(ASYNC_ENABLE, ON)` before connect / get after disconnect | `SQL_SUCCESS` | — | return, value 1 (stored per connection) |
| `SQLSetConnectAttr(DISCONNECT_BEHAVIOR, SQL_DRIVER_PROMPT)` | `SQL_ERROR` | `HYC00` | return, sql_state |
| `SQLSetConnectAttr(AUTO_IPD, 0)` | `SQL_ERROR` | `HY092` | return, sql_state |
| `SQLGetConnectAttr(AUTO_IPD)` | `SQL_SUCCESS` | — | return, value 0 |
| `SQLGetConnectAttr(METADATA_ID)` (default) | `SQL_SUCCESS` | — | return, value 0; report has `request get_attribute` |
| `SQLSetConnectAttr(METADATA_ID, 1)` / `SQLGetConnectAttr(METADATA_ID)` | `SQL_SUCCESS` | — | return, value 1; report has `request set_attribute` and `request get_attribute` |
| `SQLSetConnectAttr(METADATA_ID, 2 / -1)` | `SQL_ERROR` | `HY024` | return, sql_state; stored value unchanged |
| `SQLSetConnectAttr(METADATA_ID, 1)` before connect / get after disconnect | `SQL_SUCCESS` | — | return, value 1 (stored per connection) |
| `SQLSetConnectAttr(trace/trace-file/translation/cursor-library/enlistment, any)` / get | `SQL_ERROR` | `HYC00` | return, sql_state |
| `SQLSetConnectAttr(unknown)` / `SQLGetConnectAttr(unknown)` | `SQL_ERROR` | `HY092` | return, sql_state |
| `SQLSetConnectAttr(QUERY_TIMEOUT, 5)` at connection scope | `SQL_ERROR` | `HY092` | return, sql_state |
| `SQLGetConnectAttr(CONNECTION_DEAD)` connected / unconnected / after disconnect | `SQL_SUCCESS` | — | `SQL_CD_FALSE` / `SQL_CD_TRUE` / `SQL_CD_TRUE`; no report line |
| `SQLSetConnectAttr(CONNECTION_DEAD, 0)` | `SQL_ERROR` | `HY092` | return, sql_state; no report line |
| forwarded set/get on a never-connected DBC and after disconnect | `SQL_SUCCESS` | — | the stored values persist; no `08003` |
| a second connection's forwarded `ACCESS_MODE` | `SQL_SUCCESS` | — | each `connection_id` has its own value |
| mock `set-attribute-fail`, host-legal `ACCESS_MODE` set | `SQL_ERROR` | `MOCK_SIDECAR_SQLSTATE` (default `HY000`) | return, sql_state, mock message |
| mock `get-attribute-fail`, `ACCESS_MODE` get | `SQL_ERROR` | `MOCK_SIDECAR_SQLSTATE` (default `HY000`) | return, sql_state, mock message |
| forwarded connection call after the sidecar exits | `SQL_ERROR` | `08S01` | return, sql_state |
| null / wrong-type / freed / stale DBC | `SQL_INVALID_HANDLE` | — | return |

## Replay plan

- `DriverApi` methods needed: the existing `set_stmt_attr_handle`,
  `get_stmt_attr_handle`, `free_handle`, and `get_desc_field_numeric`; the
  runner's `desc` and `null` value kinds cover every captured step. No new
  scenario is added for either scope, so `REQUIRED_SCENARIOS`, the replay
  runner, `SUPPORTED_CALLS`, and `KNOWN_CALLS` are unchanged, and
  `test-data/expected/function-baselines.json` is unchanged.
- Replay test location and scenario filter: `test-harness/src/function_baseline_replay.rs`
  replays every `replay == "flex" && portability == "portable"` scenario.
  `set_stmt_attr_app_row_desc_implicit_apd` is `dm` and never replays.
- `PENDING_REPLAY` entries this spec adds or removes: none. At HEAD the four
  descriptor-assignment scenarios are already golden
  (`set_stmt_attr_app_descriptor_assignment`,
  `set_stmt_attr_app_desc_assignment_round_trip`,
  `set_stmt_attr_app_desc_revert_to_implicit`,
  `free_desc_dissociates_app_descriptors`), and
  `set_stmt_attr_app_row_desc_implicit_apd` stays `dm`.
- Grouped closeout `sql-attr-metadata-id-async-adr-closeout` DEF test mapping:
  - `DEF-2026-12-23-java-catalog-identity-statistics-privileges` →
    `samples/java-sample/src/test/java/dev/flexconnect/odbc/model/CatalogIdentityTest.java`
    (phase-0 spec scenarios 32-35) and
    `samples/java-sample/src/test/java/dev/flexconnect/odbc/backend/CatalogMetadataIdTest.java`
    (scenarios 36-38). These are Java sample JUnit tests, not replay scenarios
    (`n/a` classification); nothing enters the golden replay set or
    `PENDING_REPLAY`.
  - `DEF-2026-12-23-sql-attr-metadata-id-all-special-values` → existing tests
    `sdk/abi-tests/tests/catalog_tables_columns.rs::tables_metadata_id_true_all_catalogs_literal`,
    `::tables_metadata_id_true_table_type_unaffected`,
    `test-harness/src/bin/mock_sidecar/handlers/catalog.rs::tables_metadata_id_true_disables_special_enumerations`,
    and `test-harness/tests/statement_tables.rs::tables_metadata_id_true_all_catalogs_literal`,
    `::tables_metadata_id_true_table_type_unaffected`,
    `::tables_metadata_id_schema_enumeration_false_only`. No scenario, golden
    entry, or `PENDING_REPLAY` changes for this closure.
  - `DEF-2026-12-23-odbc-async-adr-0002-amendment` → ADR 0002 §8 as amended
    (2026-12-24) and the grill notes in
    `docs/adr/grill-notes/0002-ipc-concurrency-cancellation-grill-notes.md`; the existing
    async scenarios/tests listed above (`stmt_attr_async_enable_inherit_and_override`,
    `async_*`, `stmt_attr_forwarded_async_enable_on`,
    `stmt_attr_forwarded_unsupported`, `stmt_attr_forwarded_invalid_discrete`,
    `connect_attr_forwarded_async_enable`, and `get_info_default_async_mode`)
    are unchanged with their existing classifications. Validation command:
    `.\scripts\check-adr-grill.ps1 -BaselineRef origin/main`.
- Scenario outcomes: the five captured scenarios keep their existing
  classifications (four golden, one `dm`); every forwarded-policy row for
  statement scope and every connection-scope row is `replay: none` /
  `portability: portable` (the invalid-handle row is `none`/`dm`), is not
  replayed by `--replay`, and is not pending. No connection scenario is green
  or red in the captured replay set because none enters it. The host-owned
  `stmt_attr_concurrency_substitution_order`,
  `stmt_attr_max_rows_substitution_lifetime`, and
  `stmt_attr_keyset_size_substitution_lifetime` rows are `replay: none` /
  `portability: portable` (host-defined, ADR 0012 decision 2), are not replayed
  by `--replay`, and are not pending; they are pinned directly by the SDK and
  ABI tests below. `SQL_ATTR_KEYSET_SIZE`, `SQL_ATTR_MAX_LENGTH`, and
  `SQL_ATTR_ASYNC_ENABLE` are host-owned, so they add no forwarding capture or
  report-line requirement; their new rows — `stmt_attr_max_length_round_trip`,
  `stmt_attr_max_length_get_data_first_call`,
  `stmt_attr_max_length_get_data_buffer_too_small`,
  `stmt_attr_max_length_fetch_bind_col`,
  `stmt_attr_max_length_connection_scope_unknown`,
  `stmt_attr_async_enable_inherit_and_override`, `async_mode_info_statement`,
  `async_complete_async_export_and_functions`,
  `async_exec_direct_polling_completes`,
  `async_complete_async_polling_completes`,
  `async_prepare_and_execute_async`,
  `async_more_results_and_host_local_synchronous`,
  `async_catalog_functions_async`,
  `async_fetch_page_async_and_buffered_row_sync`,
  `async_describe_param_async`, `async_polling_ignores_arguments`,
  `async_validation_errors_return_synchronously`,
  `async_in_flight_function_gate`, `async_cancel_in_flight`, and
  `async_worker_uses_data_slot` (plus the revised
  `stmt_attr_forwarded_async_enable_on`,
  `stmt_attr_forwarded_unsupported`,
  `stmt_attr_forwarded_invalid_discrete`, and
  `connect_attr_forwarded_async_enable`) are all `replay: none` /
  `portability: portable`, are not replayed by `--replay`, and are not
  pending; they are pinned directly by the SDK/mock and ABI tests below. This
  spec adds no `REQUIRED_SCENARIOS` entry and changes no baseline.
- Phase-4 `get_info_default_async_mode` is unchanged as a captured flex/portable
  golden scenario: its baseline already records `value: 2`,
  `stringLength: 4`, with `match: ["return"]`, so updating the scenario comment
  and spec from the old architect default 0 to `SQL_AM_STATEMENT` (2) needs no
  recapture and the replay stays green. The host-local `SQLGetInfo` report check
  is part of that scenario's SDK coverage.
- `SQL_ATTR_METADATA_ID` outcomes: every new scenario in the statement,
  connection, and catalog tables above (`stmt_attr_metadata_id_round_trip`,
  `stmt_attr_metadata_id_invalid_value`,
  `stmt_attr_metadata_id_inherit_and_override`,
  `connect_attr_metadata_id_round_trip`,
  `connect_attr_metadata_id_invalid_value`, the per-function
  `*_metadata_id_true_identifier_semantics` and
  `*_metadata_id_true_null_identifiers` rows, the `tables_metadata_id_true_*`
  rows, `metadata_id_scope_inherit_and_override_in_catalog`, and
  `wide_metadata_id_true_identifier_semantics`) is `replay: none` /
  `portability: portable`, is not replayed by `--replay`, and is not pending.
  They are pinned by the SDK/mock tests, ABI tests, and Java-sample tests named
  below. The existing captured catalog scenarios never set the attribute and
  remain golden green under the `SQL_FALSE` default; no `REQUIRED_SCENARIOS`,
  `SUPPORTED_CALLS`, `KNOWN_CALLS`, or baseline JSON entry changes for this
  slice.
- Assertions: `step_matches` over return, SQLSTATE, and the recorded `result`
  values for the captured scenarios; direct `assert_eq!` and
  `expect_sqlstate` for the host/ABI rows, plus `SidecarConfig::reported()` for
  the report lines and `SidecarConfig::set_mode` for the fault modes.

## Conflicts / pending

- No capture/reference conflict: SQLSRV32 returns `SQL_SUCCESS` for the
  descriptor assignment, `HY017` for the implicit APD, and dissociates on
  `SQL_NULL_DESC` and on descriptor free, matching the reference.
- The perceived ADR 0010-vs-reference `SQL_ATTR_CONCURRENCY` conflict is
  resolved without a deviation. The reference orders `SQL_CONCUR_VALUES` ->
  `SQL_CONCUR_ROWVER` and vice versa, and `SQL_CONCUR_LOCK` ->
  `SQL_CONCUR_ROWVER`/`SQL_CONCUR_VALUES`, but flex supports no optimistic
  concurrency and no locking, so every ordered alternative is itself
  unsupported. The driver then falls back to `SQL_CONCUR_READ_ONLY`, the only
  concurrency it supports, under the reference's general "substitutes a
  different concurrency" rule; the reference names no value for this case. The
  host behavior is `SQL_SUCCESS_WITH_INFO`/`01S02` with a read-back of
  `SQL_CONCUR_READ_ONLY` while the substituted cursor is open, and the
  substitute is restored to the requested value on cursor close. ADR 0010
  decision 2 records the ordered alternatives, the read-only fallback, and the
  restore rule.
- `set_concurrency_values` and `set_concurrency_lock` are a permanent capture
  deviation, never the host expectation: SQLSRV32 accepts both natively
  (`SQL_SUCCESS`, no `01S02`). They stay in `PENDING_REPLAY` with the
  `docs/archive/deferred.md` 2026-12-08 reason; no baseline or capture change is made
  here.
- The reference's `01S02` lifetime rule is the authority for
  `SQL_ATTR_MAX_ROWS` and `SQL_ATTR_KEYSET_SIZE`: the substitute is valid until
  the cursor closes, then the statement attribute reverts to its previous
  (requested) value. The MAX_ROWS `01S02` sentence and the KEYSET_SIZE
  "substitutes that size" sentence are reference-explicit, so no capture is an
  oracle and no deviation is recorded.
- Moving `SQL_ATTR_KEYSET_SIZE` from the forwarded set to the host-owned set
  changes no wire message and no substitution policy (0 applied, positive
  `01S02` + 0, negative `HY024`); it changes only the owner and the lifetime
  restoration. `SetAttributeRequest`/`GetAttributeRequest` and the sidecar
  store are unchanged, and the host simply never sends the identifier.
- The stale `.claude/rules/odbc-behavior.md` sentence that lists keyset size as
  sidecar-owned is outside this task's edits; task `7-rules-doc-sweep` covers
  it. Do not edit `.claude/` here.
- No new SQL Server capture is expected. The forwarded attribute values are
  driver-defined; the reference is explicit for the `HYC00`/`HY024`/`01S02`/
  `HY092` states, so it decides them and the mock's report/fault mode is the
  forwarding oracle. The host cannot be pre-checking because the fault-mode
  test feeds a host-legal value and requires the sidecar's failure.
- `HY024` (explicit descriptor on another connection) is reference-derived:
  the capture context and the replay state hold one connection, so a
  two-connection capture could not replay. The host verifies the descriptor's
  connection and returns `HY024`.
- The `HY017` scenario is `dm`: the captured diagnostic is
  `[Microsoft][ODBC Driver Manager] Invalid use of an automatically-allocated
  descriptor handle`. The direct-FFI rule is reference-derived and host-tested.
- `QUERY_TIMEOUT` and `ROW_ARRAY_SIZE` no longer substitute in this driver:
  the reference's `01S02` clauses are conditional on data-source minimums and
  maximums that this driver does not define, so every non-negative timeout and
  every array size at least 1 is stored. The earlier spec rows (`0` only and
  "2 substitutes to 1") were stale; this spec matches the reference and the
  current tests. No behavior change.
- The forwarded attributes serialize through the environment channel for both
  scopes, so a transport failure is `08S01` and a malformed reply is `HY000`
  (ADR 0012 decision 5). A connection-attribute request that misses the
  mirrored `SQL_ATTR_CONNECTION_TIMEOUT` deadline is `HYT01`, the settled
  connection-timeout source (`docs/archive/deferred.md`, 2026-12-08); the
  `SQLSetConnectAttr` `SQL_ATTR_CONNECTION_TIMEOUT` description's `HYT00`
  sentence is the same documented deviation and does not change this row.
- No connection-form capture/reference conflict: the values are driver-defined
  and the reference is explicit for the `HY024`/`HYC00`/`HY092`/`HY009`/
  `HY090`/`24000` states. The capture is not an oracle, and the existing
  `test-harness/tests/connection_attributes.rs` and
  `sdk/abi-tests/tests/connect.rs::connection_attributes_through_the_dll` pin
  today's outcomes; this slice moves where they are produced, not what they are.
- Null `ValuePtr` versus a bad application length for `CURRENT_CATALOG` is not
  a reference conflict: a null pointer is the `null` oneof and the sidecar's
  `HY009`; a non-null pointer with a negative or odd length cannot be decoded
  by the host and is `HY090` with no frame. The sidecar never sees the
  application buffer or length.
- `SQL_ATTR_CONNECTION_DEAD`, the pending-result `24000`, and the post-connect
  `HY011` stay host-owned: only the host knows the connected flag, the live
  statements' results, and its own connect state. They are not in the sidecar
  store and send no frame; `SQL_ATTR_CONNECTION_DEAD` on set is `HY092`
  (read-only), which is reference-explicit.

### SQL_ATTR_MAX_LENGTH and async execution

- **No SQL Server capture for either host-local behavior.** `MAX_LENGTH` is a
  host-side pre-conversion truncation on data the sidecar already returned;
  `ASYNC_ENABLE` and `SQL_ASYNC_MODE` are host-owned values with no frame. The
  reference is explicit for the SQLSTATEs, the truncation order, the indicator
  values, and the polling return codes; the mock sidecar and direct-FFI/ABI
  tests are the oracle. `get_info_default_async_mode` already captures
  `SQL_AM_STATEMENT` (2), which matches the reference and the host-local value;
  no baseline or CSV change is made.
- **`SQL_ATTR_MAX_LENGTH` source encoding/character boundary is reference-silent.**
  The reference says the cap applies to character/binary source **bytes**
  before conversion (step 3 of `SQLGetData`, step 2 of `SQLFetch`) and that the
  data source typically performs it, so it does not state the wire encoding or
  how a cap inside a multi-byte character behaves. Flex applies the cap to the
  source value in memory before conversion: UTF-8 byte count for character
  source, longest valid UTF-8 prefix <= N (no split code point, no invalid
  bytes), raw bytes for binary source, then normal conversion. The indicator is
  the `MAX_LENGTH` attribute value (not the actual untruncated or kept byte
  count) per the reference's explicit sentence; a too-small application buffer
  still returns `01004` for `BufferLength` truncation with the same indicator.
  This is a documented flex rule where the reference is silent, not a deviation
  from an explicit rule.
- **Statement-scope `SQL_ATTR_ASYNC_ENABLE` wording conflicts with the polling
  page.** The SQLSetStmtAttr attribute table marks the attribute read-only for a
  driver whose `SQLGetInfo(SQL_ASYNC_MODE)` is `SQL_AM_STATEMENT`/`SQL_AM_CONNECTION`,
  saying a statement-level driver cannot set it at statement scope; the
  "Asynchronous Execution (Polling Method)" page says a statement-level driver
  sets it with `SQLSetStmtAttr` and that statement scope returns `HYC00` only
  when the mode is `SQL_AM_CONNECTION`. The architect's plan follows the
  polling page: `SQL_AM_STATEMENT` supports statement-level enable/disable and
  the statement value overrides the connection default. No capture is affected
  (SQL Server's DM/driver is not a host-local oracle here); the conflict is
  resolved by decision, not recorded as a deferred deviation.
- **Connection-scope `SQL_ATTR_ASYNC_ENABLE` "before an active statement"
  footnote is not enforced.** The reference says to set it before an active
  statement and gives no SQLSTATE on the attribute row. Flex stores the
  connection value at any time as the default for statements that have no
  statement-level override; an invalid value is still `HY024`.
- **Polling-page allowed list vs its example is internally inconsistent.** The
  prose allows calls on other statements of the connection and `SQLGetInfo`,
  while the example marks `SQLGetInfo(hdbc1)` `HY010` and shows `hstmt2` on the
  same connection succeeding. Flex follows the architect's per-connection gate:
  a call on that statement or its connection other than the original
  function/`SQLCompleteAsync`/`SQLCancel` and the allowed list is `HY010`; the
  allowed host-local calls succeed, and any allowed call that needs the
  occupied single data round-trip slot returns `HY010`. No server streaming or
  protocol change is introduced. The host-local polling design is recorded in
  ADR 0002 §8 as amended (2026-12-24), with the accompanying grill notes in
  `docs/adr/grill-notes/0002-ipc-concurrency-cancellation-grill-notes.md`; no amending ADR
  item remains open.
- **Async-capable set is driver-defined.** The reference says whether a
  function executes synchronously or asynchronously is driver-specific, so
  keeping the host-local functions, `SQLSetPos` wire operations,
  `SQLBulkOperations`, and `SQLParamData` synchronous while async is enabled
  (and making `SQLFetch` async only when a page request is needed) is a
  documented slice choice, not a deviation. A follow-up can extend the set.
- **`SQLCompleteAsync` is ODBC 3.8, Driver-Manager-only per the reference.**
  Flex exports the ANSI entrypoint directly (no wide form exists in the
  reference) so direct-FFI callers and the ABI tier can use it; through a newer
  Driver Manager the call may be intercepted by the DM. `SQLGetFunctions`
  reports `SQL_API_SQLCOMPLETEASYNC` (1551) supported; the ODBC 2.x array
  cannot represent ids >= 100, so that representation is unchanged.

### SQL_ATTR_METADATA_ID

- **The reference states no precedence or inheritance rule.** The fetched
  SQLSetStmtAttr and SQLSetConnectAttr pages say only that the attribute "can
  also be set on the connection level" / "can also be set on the statement
  level" and "can be set at either the connection level or the statement
  level". The flex rule (statement override, otherwise connection inheritance,
  otherwise `SQL_FALSE`, with the statement get reporting the effective value)
  is the architect's planned resolution, not a quoted reference sentence; no
  capture is an oracle. It is a documented flex decision, not a deviation from
  an explicit reference rule.
- **`HY009` covers every identifier argument.** Each of the ten catalog pages
  lists `HY009` for a null identifier argument under `SQL_TRUE` (`CatalogName`
  conditioned on `SQL_CATALOG_NAME` returning support; flex returns `"Y"`), and
  the `Arguments in Catalog Functions` / `Identifier Arguments` pages state the
  unconditional null-pointer rule. The required table names stay `HY009` in
  both modes (`SQLPrimaryKeys`, `SQLStatistics`, `SQLSpecialColumns`,
  `SQLColumnPrivileges` `TableName`; `SQLForeignKeys` both table names null,
  with a single null table a mode selector only under `SQL_FALSE`). There is no
  contradiction to defer.
- **`SQL_ALL_*` interaction is genuinely ambiguous; flex resolution confirmed.**
  The reference states the `SQL_ALL_CATALOGS`/`SQL_ALL_SCHEMAS`/
  `SQL_ALL_TABLE_TYPES` special semantics without saying whether `SQL_TRUE`
  preserves them, while the identifier rule makes `%` literal. The architect
  confirmed flex's resolution on 2026-12-24 (no deferred item remains): `%` in
  a `SQL_TRUE` identifier argument is literal (so `("%", "", "")` does not
  enumerate under `SQL_TRUE`), and the `TableType` value list is unaffected;
  Power BI schema enumeration applies only under `SQL_FALSE`. The existing
  tests named in "SQL_ATTR_METADATA_ID semantics" and the replay plan prove it.
- **The two-scope width wording differs in the reference itself**: the
  statement page says `SQLULEN`, the connection page says `SQLUINTEGER`; the
  `SQLGetStmtAttr` argument rule permits writing only the lower 32 bits, so the
  host writes 4 bytes at both scopes. No deviation.
- **No new SQL Server capture is required or added.** The attribute values and
  identifier behavior are reference-explicit and driver-defined; the baseline
  never sets the attribute, so the captures exercise the `SQL_FALSE` default
  and are unaffected. The mock and Java sample are the forwarding/identifier
  oracles; the reduced Rust/C# starters keep the ADR 0015 `HYC00` gap.
- **Live sidecar vs sample wording history.** Earlier phase-0/4/5 catalog
  specs said the attribute was rejected with `HYC00`; phase 5 implements it in
  the sidecar and the full backends, so those statements now read as the
  `SQL_FALSE` default / implemented rule (updated in this fixture slice).

## Conformance tests

- `test-harness/tests/statement_attributes.rs::statement_attributes` (extended)
  — the host-owned defaults, read-backs, the `SQL_ATTR_MAX_ROWS` cursor cap
  (within a page, restored to unlimited, and the `01S02` set on an open cursor),
  the `01S02` cursor substitutions, the `24000`/`HY011` sequencing gates, and
  every host-owned error path in the table. Exact `SQL_ATTR_MAX_ROWS`
  assertions: a set with no cursor open is `SQL_SUCCESS` and reads back the
  request; with the cursor open at a limit of 3, a set to 5 is
  `SQL_SUCCESS_WITH_INFO` with diagnostic `01S02` and the get still reads back 3
  (the effective limit); `SQLCloseCursor` and separately
  `SQLFreeStmt(SQL_CLOSE)` restore the requested 5, and a re-execute uses and
  reports 5. Exact `SQL_ATTR_KEYSET_SIZE` assertions: the default get is
  `(SQL_SUCCESS, 0)`; a positive set is `SQL_SUCCESS_WITH_INFO` with `01S02`
  and reads back 0; closing the cursor restores the requested positive value;
  a re-execute re-applies the 0 substitute; a negative set is
  `SQL_ERROR`/`HY024` and leaves the value unchanged. Exact
  `SQL_ATTR_CONCURRENCY` assertions: the default get returns
  `(SQL_SUCCESS, SQL_CONCUR_READ_ONLY)`; each of `SQL_CONCUR_VALUES`,
  `SQL_CONCUR_ROWVER`, and `SQL_CONCUR_LOCK` set returns
  `SQL_SUCCESS_WITH_INFO` with diagnostic `01S02`, and the next get returns
  `(SQL_SUCCESS, SQL_CONCUR_READ_ONLY)`; `SQL_CONCUR_READ_ONLY` set returns
  `SQL_SUCCESS` with no diagnostic and the get returns `SQL_CONCUR_READ_ONLY`;
  after a substituted set and an execute, closing the cursor (`SQLCloseCursor`,
  and separately the `SQLFreeStmt(SQL_CLOSE)` path) makes the get return the
  requested value (the `01S02` temporary-substitute rule), and a further
  execute re-applies the substitute so the get is read-only again while that
  cursor is open (the reference checks the value's validity at execution
  time); the `24000` open-cursor and `HY011` prepared gates are unchanged.
- `test-harness/tests/statement_attributes.rs::statement_attributes_forwarded`
  (updated) — the forwarded policy table: `NOSCAN` round-trip; `USE_BOOKMARKS`
  `ON`/`FIXED`/`VARIABLE` `HYC00`; `ENABLE_AUTO_IPD` 1 `HYC00`;
  `SIMULATE_CURSOR` `HYC00` on set and get; the eight
  parameter-array/bookmark-pointer attributes `HYC00` on set and get; invalid
  discrete values `HY024`; unknown `HY092` on set and get. The `ASYNC_ENABLE`
  and `MAX_LENGTH` `HYC00` assertions are replaced by the host-owned round-trip,
  invalid-value, and no-report assertions; the keyset-size assertions move out
  of this test to the host-owned `statement_attributes` body.
  `SQL_ATTR_METADATA_ID` moves out of the `HYC00` group: default get 0,
  `SQL_TRUE`/`SQL_FALSE` round-trip and report lines, invalid values (2, -1)
  `HY024` leaving the value unchanged, and the 4-byte output width.
- `test-harness/tests/statement_attributes.rs::statement_attributes_max_length`
  (new, SDK + mock) — the `stmt_attr_max_length_*` rows: default 0, any-value
  round-trip at `SQLULEN` width, no report line, cursor-open set `SQL_SUCCESS`
  (no `01S02`), connection scope `HY092`; `SQLGetData` first-call truncation for
  `SQL_C_CHAR`/`SQL_C_WCHAR`/`SQL_C_BINARY` target and character/binary source
  (indicator = attribute value, `SQL_SUCCESS`, no `01004`/`01S07`), continuation
  reads, attribute change after first call, new-row reset, numeric/date
  unaffected, 0 unlimited, UTF-8 boundary rule, too-small buffer `01004` with
  the `MAX_LENGTH` indicator, and no-attribute-cut `01004` with the normal
  converted length; `SQLBindCol`/`SQLFetch`/`SQLFetchScroll` per-row truncation,
  indicator-only binding, too-small buffer combinations, fixed target ignoring
  `BufferLength`, and an unbound column read through `SQLGetData`.
- `test-harness/tests/statement_attributes.rs::statement_attributes_async_enable`
  (new, SDK + mock) — statement/connection host-owned OFF/ON round-trip,
  `HY024`, effective-value inheritance/override in both directions, pre-connect
  and post-disconnect connection storage, 4-byte width, and no report line; the
  old connection `ASYNC_ENABLE` `HYC00` assertion is replaced.
- `test-harness/tests/async_execution.rs` (new, SDK + mock) — `SQL_ASYNC_MODE`
  = 2 at 4 bytes/no report/pre-connect/`08003` after disconnect;
  `SQLCompleteAsync` export and `SQLGetFunctions` (1551 and bitmap);
  `SQLCompleteAsync` validation (`SQL_ERROR` no diagnostic for null
  `AsyncRetCodePtr`, valid DBC, async off; `SQL_INVALID_HANDLE` for bad
  handle/type; `SQL_NO_DATA` with no operation); the deterministic
  `async-hold-<operation>` mode for `SQLExecDirect`/`W`, `SQLPrepare`/`W`,
  `SQLExecute`, `SQLMoreResults`, the ten catalog functions and representative
  `W` forms, `SQLFetch`/`SQLFetchScroll` page requests, and
  `SQLDescribeParam`, polling via the original function and via
  `SQLCompleteAsync` (STILL then final code, `SQL_SUCCESS_WITH_INFO`, error
  SQLSTATE, `SQL_NO_DATA`, `SQL_NEED_DATA`), arguments ignored on poll, the
  pre-request synchronous error paths, the in-flight `HY010` gate and allowed
  list, `SQLCancel` out-of-band `HY008` and no-support `HYC00`, single data slot
  serialization across a second connection, and the synchronous behavior of the
  host-local list plus `SQLSetPos` wire operations/`SQLBulkOperations`/
  `SQLParamData` in this slice. It also verifies the report marker/release
  protocol lines and that a held request cannot hang teardown past the cap.
- `test-harness/tests/connection_get_functions.rs` (extended) — the supported
  surface grows to 66 ids: `SQL_API_SQLCOMPLETEASYNC` (1551) is `SQL_TRUE` in
  the individual query and the ODBC 3.x bitmap; the ODBC 2.x array is
  unchanged; the existing supported-function golden list is updated in this
  slice's fixture (the test's own expected list, not a baseline capture).
- `test-harness/src/bin/mock_sidecar` unit tests (extended) — the
  `async-hold`/`async-hold-<operation>` mode parser, entered/released report
  lines, release-file wait with the delay fallback and 10 s cap,
  `supports_cancel` advertisement, matching cancel `HY008`/non-matching
  `HY010`, and default `ok` mode unchanged.
- Phase-4 `tools/sqlserver-baseline/Scenarios/InfoScenarios.cs` — only the
  comment on `get_info_default_async_mode` changes from the old architect
  default 0 to `SQL_AM_STATEMENT` (2) at 4 bytes host-local; the scenario body,
  `match: ["return"]`, and the baseline JSON stay as captured.
- `test-harness/tests/statement_attributes.rs::statement_attributes_metadata_id_scope`
  (new) — statement/connection inheritance and override in both directions
  (`stmt_attr_metadata_id_inherit_and_override`), via `SQLGetStmtAttr` and
  `SQLGetConnectAttr`, including a connection change after a statement-level
  override and after no override.
- `test-harness/tests/connection_attributes.rs` metadata-id cases (extended) —
  default `SQL_FALSE`, set/get `1`/`0`, invalid `HY024`, per-connection
  independence, pre-connect/post-disconnect persistence, and report lines;
  the old `HYC00` assertions for `METADATA_ID` are replaced.
- `test-harness/tests/statement_{tables,columns,foreign_keys,statistics,procedures,procedure_columns,table_privileges,column_privileges}.rs`
  and the special-columns/primary-keys mock tests (extended or new cases) —
  the 26 catalog scenarios in the "Catalog functions (SQL_ATTR_METADATA_ID)"
  table: each function's identifier semantics under `SQL_TRUE` (folding,
  trailing spaces, quoted literal, `%`/`_` literal), null identifier `HY009`
  under `SQL_TRUE`, and the `SQL_FALSE` unchanged behavior; `SQLTables`
  additionally covers `TableType` unaffected, the `SQL_ALL_CATALOGS` literal
  resolution, and the schema-enumeration-only-under-`SQL_FALSE` rule. The mock
  sidecar implements the per-statement/per-connection store and resolves it in
  each catalog handler; the handler unit tests in
  `test-harness/src/bin/mock_sidecar/handlers/attributes.rs` pin the store
  policy (default, 0/1, `HY024`, scope resolution) and the catalog handler
  tests pin identifier normalization and null checks.
- `test-harness/tests/statement_attributes.rs::statement_attributes_forwarded_are_reported`
  (new) — `MOCK_SIDECAR_REPORT` contains `request set_attribute` and
  `request get_attribute` for a `NOSCAN` round-trip, and no such line for a
  host-owned `MAX_ROWS`/`KEYSET_SIZE`/`QUERY_TIMEOUT`/`MAX_LENGTH`/
  `ASYNC_ENABLE` round-trip or for `SQL_ASYNC_MODE` `SQLGetInfo`.
- `test-harness/tests/statement_attributes.rs::statement_attributes_sidecar_failure_is_mapped`
  (new) — with `MOCK_SIDECAR_MODE=set-attribute-fail` and `get-attribute-fail`,
  a host-legal `NOSCAN` set/get returns `SQL_ERROR` with the mock's
  `MOCK_SIDECAR_SQLSTATE` and message, proving the host maps the reply.
- `test-harness/tests/statement_attributes.rs::statement_row_number` (unchanged)
  — the live row number and its seven `24000` states.
- `test-harness/tests/statement_attributes.rs::{explicit_application_descriptors_round_trip_and_revert, explicit_application_descriptor_errors, explicit_ard_routes_bindings_headers_and_fetch, explicit_apd_routes_parameter_bindings_and_execute, explicit_descriptor_is_visible_across_statements, freeing_an_explicit_descriptor_dissociates_every_statement}`
  — the host-owned descriptor assignment (unchanged).
- `sdk/abi-tests/tests/statement.rs::attributes_through_the_dll` (extended) —
  the same host-owned and forwarded statement policy through the real DLL and C
  ABI, including that the four statement entrypoints are exported. Its
  connection-attribute assertions move to the new
  `sdk/abi-tests/tests/connect.rs::connection_attributes_through_the_dll`.
  ABI parity for `SQL_ATTR_CONCURRENCY`: `VALUES`/`ROWVER`/`LOCK` each
  `SQL_SUCCESS_WITH_INFO`/`01S02` and read back `SQL_CONCUR_READ_ONLY`;
  `READ_ONLY` `SQL_SUCCESS` and reads back unchanged; a substituted value is
  restored after the cursor closes. ABI parity for `SQL_ATTR_MAX_ROWS`: a set
  while the cursor is open is `01S02`, the get returns the effective old limit,
  and both close paths restore the requested value for the re-execute. ABI
  parity for `SQL_ATTR_KEYSET_SIZE`: a positive set is `01S02` and reads back 0,
  the close restores the request, the re-execute re-applies 0, and a negative
  value is `HY024`; neither host-owned attribute sends an attribute frame. ABI
  parity for `SQL_ATTR_MAX_LENGTH`: the 8-byte `SQLULEN` round-trip, no
  `01S02`/`HY024`, connection-scope `HY092`, and the first-call `SQLGetData` and
  `SQLBindCol`/`SQLFetch` truncation/indicator/no-`01004` assertions. ABI
  parity for `SQL_ATTR_ASYNC_ENABLE`: 4-byte OFF/ON round-trip, `HY024`,
  connection inheritance/override, pre-connect/post-disconnect. `SQLCompleteAsync`
  is exported through the DLL and reported by `SQLGetFunctions` (1551 and
  bitmap); the ABI async polling, `SQL_STILL_EXECUTING`, cancel, and `HY010`
  gate tests use the mock's `async-hold` mode. The prepared-statement `HY011`
  gate stays as already pinned.
- `sdk/abi-tests/tests/statement.rs::{set_stmt_attr_row_bind_type_through_the_dll, set_stmt_attr_row_bind_offset_ptr_through_the_dll, fetch_applies_bind_offset_through_the_dll}` — the two host-owned attributes and the fetch address arithmetic through the DLL.
- `samples/rust-sample/src/controller/statement_handler.rs` `#[cfg(test)]`
  `set_attribute_policy` / `get_attribute_policy` — the statement policy table
  at the backend/router boundary; `SQL_ATTR_MAX_LENGTH` and
  `SQL_ATTR_ASYNC_ENABLE` are host-owned and never reach the sample, so their
  sample policy rows are removed from the forwarded `HYC00` groups (the samples
  still answer them only if called directly through a mock/router unit test).
- `samples/csharp-sample/test/Backend/CsvBackendTests.cs::ForwardedAttributesAreHyc00`
  and `samples/java-sample/src/test/java/dev/flexconnect/odbc/controller/AttributePolicyTest.java`
  — statement and connection attributes at the backend/router boundary; the
  reduced C# starter returns `HYC00`, while the Java sample keeps the policy
  table; the host-owned `MAX_LENGTH`/`ASYNC_ENABLE` ids are excluded from the
  forwarded-table expectations (the host answers them).
- Cross-implementation: `flex-odbc-test-harness` with `--library` or `--dll`
  and `FLEX_ODBC_CONFORMANCE_SIDECARS` runs the shared connection lifecycle and
  the golden `--replay`/`--queries` tiers against each sample; the samples
  answer the statement-attribute messages with the existing policy table. The
  lifecycle and the replay scenarios call no connection-attribute entrypoint,
  so this tier does not exercise the connection forms.
- `sdk/abi-tests/tests/connect.rs::connection_attributes_through_the_dll`
  (new/relocated) — the ABI tier through the real DLL and C ABI: the defaults
  and forwarded round-trips, `CURRENT_CATALOG` text and truncation,
  `SQL_NO_DATA` before set, the host `24000`/`HY011`/`HY092` gates, the
  `HY024`/`HYC00`/`HY092` maps, `SQL_ATTR_CONNECTION_DEAD`, pre-connect and
  post-disconnect reads, and the report lines.
- `sdk/abi-tests/tests/statement.rs::wide_attributes_through_the_dll` (updated)
  — the W connection forms now follow the pass-through split: the same
  forwarded policy, with the byte-counted catalog `StringLength` /
  `BufferLength` / `StringLengthPtr`, the even-buffer and odd-Set-length rules,
  pair-safe truncation, and the report lines (`wide-attributes.md`).
- The Rust, C#, and Java sample dispatchers extend their existing attribute
  surface to connection scope and reproduce the same policy:
  `samples/rust-sample/src/controller/connection_handler.rs` plus the
  per-connection store and `set_attribute_policy`/`get_attribute_policy` in
  `samples/rust-sample/src/backend/csv_backend.rs`;
  `samples/csharp-sample/src/Controller/ConnectionHandler.cs`,
  `RequestRouter.cs`, `src/Backend/{ISidecarBackend.cs,CsvBackend.cs}`, and
  `test/Controller/ConnectionPolicyTests.cs` (new; the test and the C# attribute
  policy were later removed by the phase-0 C# starter reduction — the starter
  now returns `HYC00`, covered by
  `test/Backend/CsvBackendTests.cs::ForwardedAttributesAreHyc00`);
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/controller/{ConnectionHandler.java,RequestRouter.java}`,
  the backend store, and
  `src/test/java/dev/flexconnect/odbc/controller/ConnectionPolicyTest.java`
  (new). Those per-sample unit tests pin the connection policy; the
  cross-implementation tiers do not reach it.
- `test-harness/tests/connection_attributes.rs` (extended) — the SDK
  conformance tier against the mock sidecar: the host-owned
  gates (`24000`, post-connect `HY011`, `SQL_ATTR_CONNECTION_DEAD`, invalid
  handles), every forwarded connection attribute's round-trip and error map,
  pre-connect and post-disconnect reads, independent per-connection stores,
  the `request set_attribute`/`request get_attribute` report lines, the
  `set-attribute-fail`/`get-attribute-fail` mapping, and the transport
  failure. The old "host-local and unchanged" assertions are updated to the
  split.
- ABI `SQL_ATTR_METADATA_ID` parity: `sdk/abi-tests/tests/statement_attributes.rs::attributes_through_the_dll`
  and `sdk/abi-tests/tests/connect.rs::connection_attributes_through_the_dll`
  (updated) replace the `HYC00` assertions with the 0/1 round-trip, `HY024`,
  effective-value inheritance/override, and 4-byte output assertions; the
  catalog ABI tests (`tables_through_the_dll`, `columns_through_the_dll`,
  `primary_keys_through_the_dll`, `foreign_keys_through_the_dll`,
  `statistics_through_the_dll`, `special_columns_through_the_dll`,
  `procedures_through_the_dll`, `procedure_columns_through_the_dll`,
  `table_privileges_through_the_dll`, `column_privileges_through_the_dll`, and
  the representative wide-form ABI tests) add the `SQL_TRUE` identifier and
  null-identifier `HY009` cases through the real DLL.
- Java sample full backend (updated/new):
  `samples/java-sample/src/test/java/dev/flexconnect/odbc/controller/AttributePolicyTest.java`
  and `ConnectionPolicyTest.java` replace the `METADATA_ID` `HYC00` expectations
  with the 0/1 store, `HY024`, and effective-value policy;
  `samples/java-sample/src/test/java/dev/flexconnect/odbc/model/CatalogIdentityTest.java`
  (revised) adds the four `SQL_TRUE` reconciled-identity tests and keeps the
  `SQL_FALSE` expectations;
  `samples/java-sample/src/test/java/dev/flexconnect/odbc/backend/CatalogMetadataIdTest.java`
  (revised) covers identifier normalization/quoted/literal-wildcard/null
  `HY009`, `SQLTables` `TableType`/enumeration/schema-enumeration rules,
  scope inheritance/override, the four reconciled catalogs' `SQL_TRUE`
  identity matching against `flex_odbc_test`/`dbo` with mock-identical rows,
  and the null `HY009` arguments through the Java catalog model
  (`TableCatalog`, `ColumnCatalog`, `PrimaryKeyCatalog`, `ForeignKeyCatalog`,
  `StatisticsCatalog`, `SpecialColumnsCatalog`, `ProceduresCatalog`,
  `ProcedureColumnsCatalog`, `TablePrivilegesCatalog`,
  `ColumnPrivilegesCatalog`, and the corresponding filter classes). These two
  tests close `DEF-2026-12-23-java-catalog-identity-statistics-privileges`
  (phase-0 spec scenarios 32-38). `WireBackend.java` resolves the stored
  attribute for each catalog request. The Rust and C# starters keep `HYC00`
  for forwarded attributes and catalog calls (ADR 0015).
- `sdk/src/odbc/attributes.rs` unit tests pin the host-owned tables and the
  output widths. Statement lifetime unit tests: extend
  `statement_max_rows_is_stored_and_negative_is_rejected` with the
  requested/effective split and the close restore; add
  `max_rows_set_while_open_reads_back_the_effective_limit` and
  `keyset_size_substitution_is_restored_on_cursor_close` (both exercise the
  effective readback while open, the close restore, and the re-execute
  re-substitution through the attribute store's cursor-close hook, which both
  FFI close paths call); update `statement_defaults_are_reported` (keyset
  default 0, `MAX_LENGTH` 0, `ASYNC_ENABLE` 0),
  `forwarded_attributes_are_not_host_owned` (keyset, `MAX_LENGTH`, and
  `ASYNC_ENABLE` are no longer forwarded), `statement_unhonored_values_are_substituted`,
  and `value_widths_match_the_reference` (keyset and `MAX_LENGTH` are host-owned
  `SQLULEN`). Add `max_length_accepts_any_value_and_reads_back_at_ulength`
  (including a cursor-open set with no `01S02` and the unreset close) and
  `async_enable_statement_connection_inherit_override_invalid` (OFF/ON,
  `HY024`, effective get, connection storage), and add the async/in-flight and
  `SQLGetInfo(SQL_ASYNC_MODE)` helper tests at the same layer (`SQL_ASYNC_MODE`
  value 2 at 4 bytes, no request). The
  deadline mirror is pinned by
  `connection_deadline_mirror_records_successful_timeout_sets` (a successful
  `LOGIN_TIMEOUT`/`CONNECTION_TIMEOUT` set stores the deadline and `0` clears
  it) and `connection_deadline_mirror_ignores_other_attributes` (another
  identifier leaves it unchanged). The rejected-set path is a guard in
  `sdk/src/odbc/ffi/connection.rs` that records the timeout only when the
  forwarded set returns success; no test observes it because the mirror is not
  directly observable, and the ABI rejected-value check reads the sidecar
  store, not the mirror.
- `test-harness/tests/connection_get_functions.rs` reports the four functions
  as supported and keeps the whole supported-function surface pinned; it now
  also reports `SQL_API_SQLCOMPLETEASYNC` (1551) supported and keeps the
  66-id surface (94 exported symbols) pinned.

## Deferred

- APD/parameter bind offsets and types and parameter arrays; those attributes
  stay `HYC00` (now returned by the sidecar). Row-wise binding and
  `SQL_ATTR_ROW_BIND_OFFSET_PTR` are specified in
  `docs/test-specs/phase-5/sql-row-wise-binding.md`, and array binding, block
  cursors, `SQL_ATTR_ROWS_FETCHED_PTR`, and `SQL_ATTR_ROW_STATUS_PTR` in
  `docs/test-specs/phase-5/sql-array-binding.md` (both reference-derived, no
  capture). Explicit application-descriptor assignment is specified in this
  file; `SQL_ATTR_IMP_ROW_DESC`/`SQL_ATTR_IMP_PARAM_DESC` remain `HY017`.
- The `...W` statement attribute entrypoints have landed and are behaviorally
  identical to ANSI because no accepted statement attribute is character-valued
  (`wide-attributes.md`).
- The connection attribute forms (`SQLSetConnectAttr`/`SQLGetConnectAttr` and
  their `...W` forms) have moved to the same messages
  (`ATTRIBUTE_SCOPE_CONNECTION`) with a per-connection sidecar store. The
  host-owned remainder is `SQL_ATTR_CONNECTION_DEAD`, the pending-result
  `24000`, the post-connect `HY011`, the handle/connection-state gate, the
  catalog character ABI, and the timeout deadline mirror.
- `SQL_ATTR_QUERY_TIMEOUT` remains a statement attribute. At connection scope
  it is not accepted (the sidecar returns `HY092`, as for any unknown id).
- Statement-level asynchronous execution (polling method) is implemented in
  this slice: `SQL_ASYNC_MODE` = `SQL_AM_STATEMENT`, host-owned
  `SQL_ATTR_ASYNC_ENABLE` at both scopes, worker-based polling, out-of-band
  `SQLCancel`, and `SQLCompleteAsync`. Out of scope and deferred: notification
  mode (`SQL_ATTR_ASYNC_ENABLE` event/`SQL_ATTR_ASYNC_STMT_EVENT`), connection-level
  asynchronous execution, server streaming, and making `SQLSetPos` wire
  operations/`SQLBulkOperations`/`SQLParamData` asynchronous.
  `SQL_ATTR_QUERY_TIMEOUT` remains the request deadline (async requests keep
  it). The async design is recorded in ADR 0002 §8 as amended (2026-12-24),
  with the grill notes in
  `docs/adr/grill-notes/0002-ipc-concurrency-cancellation-grill-notes.md`; no amending ADR
  item remains open, and no driver behavior is blocked on it.
- `SQL_ATTR_KEYSET_SIZE` is host-owned (moved out of the forwarded set) so the
  host can observe its own cursor close: it stores the requested value, applies
  the 0 substitute while a cursor is open, and restores the request on
  `SQLCloseCursor`/`SQLFreeStmt(SQL_CLOSE)`. The wire messages and the
  substitution policy are unchanged; only ownership and the `01S02` lifetime
  move host-side.
- `SQL_ATTR_METADATA_ID` is implemented (no longer deferred): statement and
  connection store, effective-value resolution, `HY024`, and identifier
  semantics in the sidecar and the Java sample (the mock is the SDK backend).
  The reference ambiguity for the `SQL_ALL_*` special values under `SQL_TRUE`
  is resolved by the architect's 2026-12-24 confirmation (`%` is a literal
  identifier under `SQL_TRUE`; `TableType` is unaffected; Power BI schema
  enumeration applies only under `SQL_FALSE`) and proved by the existing
  host/mock tests named in "SQL_ATTR_METADATA_ID semantics" and the replay
  plan; no open item remains. The other `HYC00` attributes remain deferred as
  listed above.
