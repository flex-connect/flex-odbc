# SQLGetTypeInfoW (Phase 5)

## Reference

- [SQLGetTypeInfo function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgettypeinfo-function?view=sql-server-ver17)
  (fetched 2026-12-04; source of the digest: the Syntax block, the
  `DataType`/`SQL_ALL_TYPES` argument rule, the Returns line, the complete
  Diagnostics/SQLSTATE table, and the Comments on result ordering and the 19
  result-set columns)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  (fetched 2026-12-04; states count-of-characters vs count-of-bytes, defines
  count-of-characters as WCHAR (16-bit words) for Unicode functions, and lists
  `SQLGetTypeInfo` among the functions with ANSI and W versions)
- Windows SDK `um/sqlucode.h` (10.0.26100.0), line 270, declares
  `SQLRETURN SQL_API SQLGetTypeInfoW(SQLHSTMT StatementHandle, SQLSMALLINT
  DataType);` and line 933 maps `#define SQLGetTypeInfo
  SQLGetTypeInfoW`; `um/sql.h` line 809 declares the ANSI
  `SQLGetTypeInfo(SQLHSTMT StatementHandle, SQLSMALLINT DataType)`. The two
  signatures are identical.
- `um/sql.h` for `SQL_ALL_TYPES` (0), the `SQL_*` type codes, `SQL_NTS`,
  `SQL_NO_NULLS`/`SQL_NULLABLE`; `um/sqlext.h` for the SQLSTATEs.

This is a **reference-derived spec**. There is no SQL Server capture for the
wide entrypoint, no `get_type_info_*_w` baseline scenario exists, and CI has no
SQL Server, so no `ScenarioDefinition` is added and
`test-data/expected/function-baselines.json` is unchanged. The precedents are
`docs/test-specs/phase-4/sql-get-type-info.md` (the ANSI host behavior this
form mirrors), `docs/test-specs/phase-5/sql-tables-w.md` (the reference-derived
spec shape and ABI test setup), and `docs/test-specs/phase-5/sql-columns-w.md`
(PR #98; not in this branch's base). The test of record is the direct-FFI ABI
test `get_type_info_w_through_the_dll`; the capture-based replay set is
unchanged.

The target is `SQLGetTypeInfoW` only. The ANSI `SQLGetTypeInfo` is landed
(`sdk/src/odbc/ffi/statement/catalog.rs`) and is the behavioral template: the
two forms share the body (fallback and sidecar-backed, ADR 0026), the
boundary is unchanged (the only parameter is `DataType`, `SQLSMALLINT`, with no
`SQLWCHAR` pointer and no length argument), and the sidecar is unaware of the
width. ADR 0026 adds a capability-gated sidecar path shared by both forms:
with `HelloResponse.supports_type_info` false/absent the call is the host-local
fallback (`sdk/src/odbc/type_info.rs`, 18 rows, valid-unsupported empty,
`HY004`); with the bit true the host sends `GetTypeInfoRequest` and installs
the backend's rows (the backend owns the version-family table, filtering, and
ordering; the host does not remap type-info rows). No protocol change is
specific to the wide form.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLGetTypeInfo(  
     SQLHSTMT      StatementHandle,  
     SQLSMALLINT   DataType);  
```

The wide form is byte-for-byte the same signature (see the Windows SDK
citations above).

### Arguments

*StatementHandle* [Input] Statement handle for the result set.

*DataType* [Input] The SQL data type. This must be one of the values in the
[SQL Data Types](../appendixes/sql-data-types) section of Appendix D: Data
Types, or a driver-specific SQL data type. SQL\_ALL\_TYPES specifies that
information about all data types should be returned.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING, SQL\_ERROR, or
SQL\_INVALID\_HANDLE.

### SQLSTATE

When **SQLGetTypeInfo** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLGetTypeInfo** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL\_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S02 | Option value changed | A specified statement attribute was invalid because of implementation working conditions, so a similar value was temporarily substituted. (Call **SQLGetStmtAttr** to determine the temporarily substituted value.) The substitute value is valid for the *StatementHandle* until the cursor is closed. The statement attributes that can be changed are: SQL\_ATTR\_CONCURRENCY, SQL\_ATTR\_CURSOR\_TYPE, SQL\_ATTR\_KEYSET\_SIZE, SQL\_ATTR\_MAX\_LENGTH, SQL\_ATTR\_MAX\_ROWS, SQL\_ATTR\_QUERY\_TIMEOUT, and SQL\_ATTR\_SIMULATE\_CURSOR. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was open on the *StatementHandle,* and **SQLFetch** or **SQLFetchScroll** had been called. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL\_NO\_DATA, and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL\_NO\_DATA. A result set was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY004 | Invalid SQL data type | The value specified for the argument *DataType* was neither a valid ODBC SQL data type identifier nor a driver-specific data type identifier supported by the driver. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*, then the function was called and, before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called and, before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLGetTypeInfo** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The combination of the current settings of the SQL\_ATTR\_CONCURRENCY and SQL\_ATTR\_CURSOR\_TYPE statement attributes was not supported by the driver or data source. The SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_VARIABLE, and the SQL\_ATTR\_CURSOR\_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver corresponding to the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Comments

**SQLGetTypeInfo** returns the results as a standard result set, ordered by
DATA\_TYPE and then by how closely the data type maps to the corresponding ODBC
SQL data type. Data types defined by the data source take precedence over
user-defined data types. Consequently, the sort order is not necessarily
consistent but can be generalized as DATA\_TYPE first, followed by TYPE\_NAME,
both ascending. For example, suppose that a data source defined INTEGER and
COUNTER data types, where COUNTER is auto-incrementing, and that a user-defined
data type WHOLENUM has also been defined. These would be returned in the order
INTEGER, WHOLENUM, and COUNTER, because WHOLENUM maps closely to the ODBC SQL
data type SQL\_INTEGER, while the auto-incrementing data type, even though
supported by the data source, does not map closely to an ODBC SQL data type.

If the *DataType* argument specifies a data type which is valid for the version
of ODBC supported by the driver, but is not supported by the driver, then it
will return an empty result set.

The following columns have been renamed for ODBC 3.*x*. The column name
changes do not affect backward compatibility because applications bind by
column number.

| ODBC 2.0 column | ODBC 3.*x*column |
| --- | --- |
| PRECISION | COLUMN\_SIZE |
| MONEY | FIXED\_PREC\_SCALE |
| AUTO\_INCREMENT | AUTO\_UNIQUE\_VALUE |

The following columns have been added to the results set returned by
**SQLGetTypeInfo** for ODBC 3.*x*:

- SQL\_DATA\_TYPE
- INTERVAL\_PRECISION
- SQL\_DATETIME\_SUB
- NUM\_PREC\_RADIX

The following table lists the columns in the result set. Additional columns
beyond column 19 (INTERVAL\_PRECISION) can be defined by the driver. An
application should gain access to driver-specific columns by counting down from
the end of the result set rather than specifying an explicit ordinal position.

| Column name | Columnnumber | Data type | Comments |
| --- | --- | --- | --- |
| TYPE\_NAME (ODBC 2.0) | 1 | Varchar not NULL | Data source-dependent data-type name; for example, "CHAR()", "VARCHAR()", "MONEY", "LONG VARBINARY", or "CHAR ( ) FOR BIT DATA". Applications must use this name in **CREATE TABLE** and **ALTER TABLE** statements. |
| DATA\_TYPE (ODBC 2.0) | 2 | Smallint not NULL | SQL data type. This can be an ODBC SQL data type or a driver-specific SQL data type. For datetime or interval data types, this column returns the concise data type (such as SQL\_TYPE\_TIME or SQL\_INTERVAL\_YEAR\_TO\_MONTH). For a list of valid ODBC SQL data types, see [SQL Data Types](../appendixes/sql-data-types) in Appendix D: Data Types. For information about driver-specific SQL data types, see the driver's documentation. |
| COLUMN\_SIZE (ODBC 2.0) | 3 | Integer | The maximum column size that the server supports for this data type. For numeric data, this is the maximum precision. For string data, this is the length in characters. For datetime data types, this is the length in characters of the string representation (assuming the maximum allowed precision of the fractional seconds component). NULL is returned for data types where column size is not applicable. For interval data types, this is the number of characters in the character representation of the interval literal (as defined by the interval leading precision; see [Interval Data Type Length](../appendixes/interval-data-type-length) in Appendix D: Data Types). For more information on column size, see [Column Size, Decimal Digits, Transfer Octet Length, and Display Size](../appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size) in Appendix D: Data Types. |
| LITERAL\_PREFIX (ODBC 2.0) | 4 | Varchar | Character or characters used to prefix a literal; for example, a single quotation mark (') for character data types or 0x for binary data types; NULL is returned for data types where a literal prefix is not applicable. |
| LITERAL\_SUFFIX (ODBC 2.0) | 5 | Varchar | Character or characters used to terminate a literal; for example, a single quotation mark (') for character data types; NULL is returned for data types where a literal suffix is not applicable. |
| CREATE\_PARAMS (ODBC 2.0) | 6 | Varchar | A list of keywords, separated by commas, corresponding to each parameter that the application may specify in parentheses when using the name that is returned in the TYPE\_NAME field. The keywords in the list can be any of the following: length, precision, or scale. They appear in the order that the syntax requires them to be used. For example, CREATE\_PARAMS for DECIMAL would be "precision,scale"; CREATE\_PARAMS for VARCHAR would equal "length." NULL is returned if there are no parameters for the data type definition; for example, INTEGER. The driver supplies the CREATE\_PARAMS text in the language of the country/region where it is used. |
| NULLABLE (ODBC 2.0) | 7 | Smallint not NULL | Whether the data type accepts a NULL value: SQL\_NO\_NULLS if the data type does not accept NULL values. SQL\_NULLABLE if the data type accepts NULL values. SQL\_NULLABLE\_UNKNOWN if it is not known whether the column accepts NULL values. |
| CASE\_SENSITIVE (ODBC 2.0) | 8 | Smallint not NULL | Whether a character data type is case-sensitive in collations and comparisons: SQL\_TRUE if the data type is a character data type and is case-sensitive. SQL\_FALSE if the data type is not a character data type or is not case-sensitive. |
| SEARCHABLE (ODBC 2.0) | 9 | Smallint not NULL | How the data type is used in a **WHERE** clause: SQL\_PRED\_NONE if the column cannot be used in a **WHERE** clause. (This is the same as the SQL\_UNSEARCHABLE value in ODBC 2.*x*.) SQL\_PRED\_CHAR if the column can be used in a **WHERE** clause, but only with the **LIKE** predicate. (This is the same as the SQL\_LIKE\_ONLY value in ODBC 2.*x*.) SQL\_PRED\_BASIC if the column can be used in a **WHERE** clause with all the comparison operators except **LIKE** (comparison, quantified comparison, **BETWEEN**, **DISTINCT**, **IN**, **MATCH**, and **UNIQUE**). (This is the same as the SQL\_ALL\_EXCEPT\_LIKE value in ODBC 2.*x*.) SQL\_SEARCHABLE if the column can be used in a **WHERE** clause with any comparison operator. |
| UNSIGNED\_ATTRIBUTE (ODBC 2.0) | 10 | Smallint | Whether the data type is unsigned: SQL\_TRUE if the data type is unsigned. SQL\_FALSE if the data type is signed. NULL is returned if the attribute is not applicable to the data type or the data type is not numeric. |
| FIXED\_PREC\_SCALE (ODBC 2.0) | 11 | Smallint not NULL | Whether the data type has predefined fixed precision and scale (which are data source-specific), such as a money data type: SQL\_TRUE if it has predefined fixed precision and scale. SQL\_FALSE if it does not have predefined fixed precision and scale. |
| AUTO\_UNIQUE\_VALUE (ODBC 2.0) | 12 | Smallint | Whether the data type is autoincrementing: SQL\_TRUE if the data type is autoincrementing. SQL\_FALSE if the data type is not autoincrementing. NULL is returned if the attribute is not applicable to the data type or the data type is not numeric. An application can insert values into a column having this attribute, but typically cannot update the values in the column. When an insert is made into an auto-increment column, a unique value is inserted into the column at insert time. The increment is not defined, but is data source-specific. An application should not assume that an auto-increment column starts at any particular point or increments by any particular value. |
| LOCAL\_TYPE\_NAME (ODBC 2.0) | 13 | Varchar | Localized version of the data source-dependent name of the data type. NULL is returned if a localized name is not supported by the data source. This name is intended for display only, such as in dialog boxes. |
| MINIMUM\_SCALE (ODBC 2.0) | 14 | Smallint | The minimum scale of the data type on the data source. If a data type has a fixed scale, the MINIMUM\_SCALE and MAXIMUM\_SCALE columns both contain this value. For example, an SQL\_TYPE\_TIMESTAMP column might have a fixed scale for fractional seconds. NULL is returned where scale is not applicable. For more information, see [Column Size, Decimal Digits, Transfer Octet Length, and Display Size](../appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size) in Appendix D: Data Types. |
| MAXIMUM\_SCALE (ODBC 2.0) | 15 | Smallint | The maximum scale of the data type on the data source. NULL is returned where scale is not applicable. If the maximum scale is not defined separately on the data source, but is instead defined to be the same as the maximum precision, this column contains the same value as the COLUMN\_SIZE column. For more information, see [Column Size, Decimal Digits, Transfer Octet Length, and Display Size](../appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size) in Appendix D: Data Types. |
| SQL\_DATA\_TYPE (ODBC 3.0) | 16 | Smallint NOT NULL | The value of the SQL data type as it appears in the SQL\_DESC\_TYPE field of the descriptor. This column is the same as the DATA\_TYPE column, except for interval and datetime data types. For interval and datetime data types, the SQL\_DATA\_TYPE field in the result set will return SQL\_INTERVAL or SQL\_DATETIME, and the SQL\_DATETIME\_SUB field will return the subcode for the specific interval or datetime data type. (See [Appendix D: Data Types](../appendixes/appendix-d-data-types).) |
| SQL\_DATETIME\_SUB (ODBC 3.0) | 17 | Smallint | When the value of SQL\_DATA\_TYPE is SQL\_DATETIME or SQL\_INTERVAL, this column contains the datetime/interval subcode. For data types other than datetime and interval, this field is NULL. For interval or datetime data types, the SQL\_DATA\_TYPE field in the result set will return SQL\_INTERVAL or SQL\_DATETIME, and the SQL\_DATETIME\_SUB field will return the subcode for the specific interval or datetime data type. (See [Appendix D: Data Types](../appendixes/appendix-d-data-types).) |
| NUM\_PREC\_RADIX (ODBC 3.0) | 18 | Integer | If the data type is an approximate numeric type, this column contains the value 2 to indicate that COLUMN\_SIZE specifies a number of bits. For exact numeric types, this column contains the value 10 to indicate that COLUMN\_SIZE specifies a number of decimal digits. Otherwise, this column is NULL. |
| INTERVAL\_PRECISION (ODBC 3.0) | 19 | Smallint | If the data type is an interval data type, then this column contains the value of the interval leading precision. (See [Interval Data Type Precision](../appendixes/interval-data-type-precision) in Appendix D: Data Types.) Otherwise, this column is NULL. |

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

`SQLGetTypeInfo` is in that page's list of functions that support both Unicode
(W) and ANSI (A) versions: "**... SQLGetStmtAttr** **SQLGetTypeInfo**
**SQLNativeSql** ...".

## Resolved decisions

### 1. No wide arguments; the signature is byte-for-byte the ANSI signature

The only parameter is `DataType` (`SQLSMALLINT`). There is no `SQLWCHAR`
pointer, no length argument, and no output buffer, so the Unicode page's
count-of-characters vs count-of-bytes rule has **no applicable argument** in
this function. `sqlucode.h` line 270 declares
`SQLGetTypeInfoW(SQLHSTMT, SQLSMALLINT)`, identical to the ANSI `sql.h` line
809 declaration. The wide export therefore has exactly the ABI of
`SQLGetTypeInfo`; no length validation, no `SQL_NTS` scan, and no
`MAX_STRING_UNITS` cap apply.

### 2. Identical 19-column result set; character columns stay `SQL_VARCHAR`

`SQLGetTypeInfoW` installs exactly the same 19-column result set as ANSI
`SQLGetTypeInfo`. The character columns (`TYPE_NAME`, `LITERAL_PREFIX`,
`LITERAL_SUFFIX`, `CREATE_PARAMS`, `LOCAL_TYPE_NAME`) stay `SQL_VARCHAR`
(type code 12), with the same `SQL_SMALLINT`/`SQL_INTEGER` numeric columns; the
host does not substitute `SQL_WVARCHAR` for the wide form.

Rationale to record: the reference is silent on the W catalog result-set
column types; the project precedent is that wide catalog forms install the
identical result set (`SQLTablesW` five columns, `SQLColumnsW` eighteen
columns); and Unicode access is via `SQL_C_WCHAR` in `SQLGetData`/`SQLBindCol`,
not via a different entrypoint. This is a **documented reference gap**, not a
capture conflict.

### 3. Behavior is identical to ANSI, in the same order

Same order: handle -> connection (disconnected => `SQL_INVALID_HANDLE`) ->
clear diagnostics -> open-cursor `24000` -> `get_type_info(DataType)` (fallback:
invalid => `HY004`, statement unchanged; sidecar-backed: the request is sent
and the backend owns `HY004`) -> replace execution and prepared state,
materialize the IRD, install the result with the execute row-count rule (`-1`
non-empty page, `0` empty). The wide form takes the same capability-gated path
as ANSI: no request when `HelloResponse.supports_type_info` is false/absent,
`GetTypeInfoRequest` when true (ADR 0026 decision 1-3).

### 4. Each export keeps its own `guard_with_handle` firewall

The c6ed444 lesson: a guard wrapped around a shared helper that both exports
call gives the second export the wrong panic boundary. `SQLGetTypeInfo` and
`SQLGetTypeInfoW` each keep their own `guard_with_handle`. A shared
**unguarded** inner helper (the existing body taking `(statement_handle,
data_type)`) is acceptable and preferred; do not propose a shared *guarded*
helper.

### 5. `SQLGetFunctions` id 47 is already `true`; the wide symbol shares it

`SQL_API_SQLGETTYPEINFO` is **47** (`sdk/src/odbc/functions.rs:110`) and is
already `true`. The wide symbol shares id 47 with the ANSI symbol. This is a
**new shared id** not previously in the wide-id set, so the comment in
`test-harness/tests/connection_get_functions.rs` must add 47 to the existing
ten (base: 6, 7, 8, 11, 19, 41, 45, 54, 1010, 1011 -> eleven). The architect's
list for merged main, which includes `SQLColumnsW`'s id 40, is
6, 7, 8, 11, 19, 40, 41, 45, 47, 54, 1010, 1011 (twelve). The supported bitmap
and `assert_eq!(set_bits, 38)` do **not** change: id 47 was already set once,
so sharing it adds no bit.

### 6. Which SQLSTATEs are reachable (and which are not)

Fallback (capability withheld, `MOCK_SIDECAR_TYPE_INFO=0`): producer set is
`HY004` (invalid `DataType`) and `24000` (open cursor); `SQL_INVALID_HANDLE` is
a return code with no diagnostic; `08S01`, `HY000`, and `HYT00`/`HYT01` are
unreachable because no request is sent. Sidecar-backed (mock default,
`supports_type_info` true): the backend's rejection SQLSTATE is mapped through
the operation reply (`HY004` for an invalid/driver-unknown type, `HY000` for a
backend failure, `HYT00` on a missed `SQL_ATTR_QUERY_TIMEOUT`), a malformed
reply (missing `Result`, malformed page) is `HY000`, a transport failure is
`08S01` with the sidecar shut down, and an in-flight cancel answered by the
server is `HY008`; a successful call installs the result and clears prepared
state, while a backend rejection preserves it and a malformed success/timeout/
cancel clears it (ADR 0026 decision 5). `01000`/`01S02`/`HYC00` are not
produced: this function never substitutes an option and never rejects a valid
type for concurrency/cursor/bookmark reasons. `HY010` is not produced by this
function (async/streamed-parameter paths do not exist); the `HY010` in the
prepared-state scenario is returned by the following `SQLExecute`, not by
`SQLGetTypeInfoW`. `SQL_SUCCESS_WITH_INFO` is returned when the sidecar reply
carries a warning (ADR 0026 decision 3).

### 7. Invalid `DataType` leaves the statement unchanged

The landed ANSI host maps an invalid `DataType` to `HY004` **before**
`reset_execution`/`clear_prepared`/IRD materialization
(`statement/catalog.rs`, `type_info.rs::get_type_info`) on the fallback path.
The wide form inherits this: an `HY004` leaves the statement usable (a
following valid call succeeds, and a following `SQLExecute` is `HY010` only if
the statement had been prepared and the invalid call did not clear it). On
the sidecar-backed path a backend rejection reply (`success = false`,
including `HY004`) likewise leaves the statement unchanged (ADR 0026 decision
5). The reference's `HY004` is a return-code SQLSTATE only.

## Host behavior contract

`SQLGetTypeInfoW` mirrors ANSI `SQLGetTypeInfo` with no boundary change.
Validation and call order, checked in this order:

1. **Handle.** `guard_with_handle(SQL_HANDLE_STMT, ...)`; null, wrong-type,
   bogus, or stale/freed token -> `SQL_INVALID_HANDLE`, no diagnostic.
2. **Connection.** Resolve the statement's DBC; a disconnected connection ->
   `SQL_INVALID_HANDLE` (the state `SQLDisconnect` leaves behind, D1). Not
   `08003`.
3. **Clear diagnostics** (`stmt.diags.clear()`).
4. **Open cursor.** A result currently installed on the statement ->
   `SQL_ERROR`/`24000`, before `DataType` is validated or any state changes;
   the open cursor is not replaced or closed.
5. **Resolve `DataType`.**
   - **Fallback** (`supports_type_info` false/absent): `type_info::get_type_info`
     — `SQL_ALL_TYPES` (0) -> 18 rows; one of the 18 published codes -> that
     row; a valid ODBC SQL type outside the 18 (`type_info::is_valid_sql_type`)
     -> the same 19 columns with zero rows; anything else ->
     `SQL_ERROR`/`HY004`, statement unchanged.
   - **Sidecar-backed** (`supports_type_info` true): send
     `GetTypeInfoRequest { connection_id, statement_id, data_type, max_rows:
     stmt.page_rows(), max_bytes: HOST_PAGE_BYTES }` under
     `SQL_ATTR_QUERY_TIMEOUT`; `data_type` is forwarded unchanged (the host
     does not apply `is_valid_sql_type`); the reply is the existing
     `OperationResponse` with `Result` and the first bounded `Page`, and later
     pages use `FetchRequest`. A backend rejection (`success = false`, including
     `HY004`) is mapped through the reply and leaves the statement unchanged; a
     successful reply without `Result`, or a malformed page, is `HY000` and
     clears local state; a transport failure is `08S01` with the sidecar shut
     down.
6. **Install.** On success: `stmt.reset_execution()`,
   `stmt.clear_prepared()`, `stmt.ird.materialize(&catalog.result.columns)`,
   then install `ResultSet::with_limit(catalog.result, catalog.page,
   stmt.attributes.max_rows())`; on the sidecar-backed path the catalog result
   is installed unmapped (no ODBC 2.x `DATA_TYPE` or `COLUMN_SIZE` remap). Row
   count is fixed at install: `0` when the initial page is empty and not
   `has_more`, otherwise `-1` (`handles::UNKNOWN_ROW_COUNT`).
   `stmt.mark_executed(row_count)`. Static cursor and bookmark behavior follow
   the sidecar capabilities (`supports_static_cursor`/`supports_bookmarks`).
7. **No width-specific frame.** The sidecar is unaware of the entrypoint width:
   the ANSI and wide forms send the identical `GetTypeInfoRequest` and install
   the identical reply.

Result-set shape (unchanged from ANSI): 19 columns in reference order, column
types `[VARCHAR 12, SMALLINT 5, INTEGER 4, VARCHAR 12, VARCHAR 12, VARCHAR 12,
SMALLINT 5, SMALLINT 5, SMALLINT 5, SMALLINT 5, SMALLINT 5, SMALLINT 5,
VARCHAR 12, SMALLINT 5, SMALLINT 5, SMALLINT 5, SMALLINT 5, INTEGER 4,
SMALLINT 5]`; on the fallback 18 rows in `DATA_TYPE` order `-9` (`wvarchar`),
`-8` (`wchar`), `-7` (`bit`), `-5` (`bigint`), `-3` (`varbinary`), `1`
(`char`), `3` (`decimal`), `4` (`integer`), `5` (`smallint`), `7` (`real`),
`8` (`double precision`), `9` (`date`), `10` (`time`), `11` (`timestamp`),
`12` (`varchar`), `91` (`date`), `92` (`time`), `93` (`timestamp`), with
`has_more == false`; on the sidecar-backed path the backend's rows (the mock's
15-row version-family table under ODBC 3.x/2.x, or the mode's distinct table),
`has_more` from the reply.

ANSI parity: for every `DataType`, the wide and ANSI calls install byte-identical
results (same columns, same rows, same row count). The wide form differs only in
its export name; wide access to the text is a `SQL_C_WCHAR` target in
`SQLGetData`/`SQLBindCol`, not a different result set.

### SQLSTATEs this slice produces / does not produce

- **Produced by `SQLGetTypeInfoW`:** `HY004` (fallback: a `DataType` that is
  neither `SQL_ALL_TYPES`, a valid ODBC SQL type, nor a driver-specific type
  this driver knows; sidecar-backed: the backend's failed reply for an invalid
  type) and `24000` (open cursor, before type validation).
- **Sidecar-backed path only:** `HY000` (missing `Result`, malformed page,
  unexpected reply, backend failure without another state), `HYT00` (missed
  `SQL_ATTR_QUERY_TIMEOUT`), `HY008` (in-flight cancel answered by the server),
  `08S01` (transport failure, sidecar shut down), and `SQL_SUCCESS_WITH_INFO`
  with the reply's warning diagnostic.
- **Return code only:** `SQL_INVALID_HANDLE` (null, wrong-type, stale/freed, or
  disconnected statement), with no diagnostic.
- **Not produced:** `01000`, `01004`, `01S02`, `40001`, `40003`, `HY001`,
  `HY010`, `HY013`, `HY117`, `HYC00`, `HYT01`, `IM001`, `IM017`, `IM018`. The
  function has no async, no suspended transaction, no concurrency/cursor/
  bookmark substitution, and no connection timeout; `HY010` on the
  prepared-state scenario comes from the following `SQLExecute`.
- `SQL_STILL_EXECUTING` (return code) is never returned by this function.

## Scenarios

No `ScenarioDefinition` is added: the ANSI `get_type_info_*` captures already
cover the call's shape, the wide form shares the ANSI capability-gated path
with no width-specific server behavior, and CI has no SQL Server. Each row is
a host/ABI test scenario, classified for replay. The fallback rows run with
`MOCK_SIDECAR_TYPE_INFO=0` (host-local, no `get_type_info` request); the
sidecar-backed rows run against the mock default (`supports_type_info` true).
All rows are exercised in
`sdk/abi-tests/tests/catalog_type_info.rs::get_type_info_w_through_the_dll`
(ABI step in the last column).

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `get_type_info_w_all_types` | Fallback: `SQL_ALL_TYPES` (0) installs 19 columns and the 18 rows in `DATA_TYPE` order `-9, -8, -7, -5, -3, 1, 3, 4, 5, 7, 8, 9, 10, 11, 12, 91, 92, 93`; row count `-1`; diagnostics cleared; no request. | none / portable | ABI 1 |
| `get_type_info_w_basic_type` | Fallback: one published code (4 `integer`) installs 19 columns and exactly that row; row count `-1`. | none / portable | ABI 2 |
| `get_type_info_w_valid_unsupported_type` | Fallback: a valid ODBC type outside the 18 (101) installs the same 19 columns with zero rows; row count `0`. | none / portable | ABI 3 |
| `get_type_info_w_invalid_type` | Fallback: 9999 is `SQL_ERROR`/`HY004` and leaves the statement usable. | none / portable | ABI 4 |
| `get_type_info_w_open_cursor` | An open cursor is `SQL_ERROR`/`24000` before `DataType` validation (9999 still reports `24000`), and the cursor is untouched, on both paths. | none / portable | ABI 5 |
| `get_type_info_w_clears_prepared_state` | Fallback: a successful call clears the prepared query, so the next `SQLExecute` is `HY010`. | none / portable | ABI 6 |
| `get_type_info_w_matches_ansi` | Fallback: the wide call installs the same columns, rows, and row count as ANSI `SQLGetTypeInfo`. | none / portable | ABI 7 |
| `get_type_info_w_result_metadata` | Fallback: `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`, and `SQLGetData` (including `SQL_C_WCHAR`) read the catalog IRD/page. | none / portable | ABI 8 |
| `get_type_info_w_get_functions_id` | `SQLGetFunctions` reports id 47 (`SQL_API_SQLGETTYPEINFO`) supported for the ANSI/wide pair. | none / portable | ABI 9 |
| `get_type_info_w_invalid_handles` | Null, DBC-as-STMT, freed, and post-disconnect statements are `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates invalid handles before the driver) | ABI 10 |
| `get_type_info_w_sidecar_odbc3` | Sidecar-backed (mock default): the wide call sends `get_type_info` (`request get_type_info` in the report), installs the mock's 15 rows (12 non-datetime + 91/92/93) verbatim, row count `-1`. | none / portable | ABI 11 |
| `get_type_info_w_sidecar_odbc2` | Sidecar-backed with `SQL_OV_ODBC2`: 15 rows (12 + 9/10/11), approximate-numeric `COLUMN_SIZE` 24/53, no host remap. | none / portable | ABI 12 |
| `get_type_info_w_sidecar_distinct_multipage` | Sidecar-backed `type-info-distinct` mode: driver-specific code and >500 rows; `SQLFetch` sends `FetchRequest` and installs the backend rows, not the host table. | none / portable | ABI 13 |
| `get_type_info_w_sidecar_valid_unsupported` | Sidecar-backed: codes 101/-80/144/6/-6 return `SQL_SUCCESS` with the 19 columns and zero rows. | none / portable | ABI 14 |
| `get_type_info_w_sidecar_invalid_type` | Sidecar-backed: 9999 is `SQL_ERROR`/`HY004` from the backend and preserves prepared state. | none / portable | ABI 15 |
| `get_type_info_w_sidecar_failure` | Sidecar-backed `type-info-fail`: backend failure maps its SQLSTATE, preserves prepared state, and clears diagnostics. | none / portable | ABI 16 |
| `get_type_info_w_sidecar_missing_result` | Sidecar-backed `type-info-no-result`: `HY000`, local state cleared. | none / portable | ABI 17 |
| `get_type_info_w_sidecar_malformed_page` | Sidecar-backed `type-info-malformed-page`: `HY000`, local state cleared. | none / portable | ABI 18 |
| `get_type_info_w_sidecar_timeout` | Sidecar-backed with `SQL_ATTR_QUERY_TIMEOUT`: missed deadline is `HYT00` and clears local state. | none / portable | ABI 19 |
| `get_type_info_w_sidecar_cancel` | Sidecar-backed in-flight cancel answered `HY008` clears local state. | none / portable | ABI 20 |
| `get_type_info_w_sidecar_transport` | Sidecar-backed transport failure (`die-after-connect`): `08S01`, sidecar shut down. | none / portable | ABI 21 |
| `get_type_info_w_sidecar_static_bookmarks` | Sidecar-backed static/bookmark mode: `SQLFetchScroll` bookmark positioning and column 0 bookmarks read `Row.bookmark`. | none / portable | ABI 22 |
| `get_type_info_w_sidecar_success_with_info` | Sidecar-backed warning reply installs the catalog and returns `SQL_SUCCESS_WITH_INFO` with its diagnostic. | none / portable | ABI 23 |
| `get_type_info_w_sidecar_matches_ansi` | Sidecar-backed: wide and ANSI calls send the identical `GetTypeInfoRequest` and install identical columns/rows. | none / portable | ABI 24 |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. No golden `PENDING_REPLAY`
entry and no pinned flex/portable scenario changes.

## Expected outcomes

The setup connects with `DSN=mock`. In the fallback (`MOCK_SIDECAR_TYPE_INFO=0`)
the host catalog is complete in one page (`has_more == false`), so no request
reaches the sidecar; in the sidecar-backed run (mock default) the call sends
`get_type_info` and the mock's 15-row table (or the mode's table) is installed.
"Rows" are `DATA_TYPE` values read with ANSI `SQLGetData` (column 2,
`SQL_C_SLONG`) and `TYPE_NAME` values read with `SQL_C_CHAR` (column 1) or
`SQL_C_WCHAR` where wide access is proved.

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLGetTypeInfoW` | fallback, `SQL_ALL_TYPES` (0), idle statement | `SQL_SUCCESS` | — | 19 columns; 18 rows `-9,-8,-7,-5,-3,1,3,4,5,7,8,9,10,11,12,91,92,93`; row count `-1`; no diagnostic; no request |
| `SQLGetTypeInfoW` | fallback, `DataType` 4 (`integer`) | `SQL_SUCCESS` | — | 19 columns; one row `integer`/4; row count `-1` |
| `SQLGetTypeInfoW` | fallback, `DataType` 101 (valid, unsupported) | `SQL_SUCCESS` | — | 19 columns; zero rows; row count `0` |
| `SQLGetTypeInfoW` | fallback, `DataType` 9999 (invalid) | `SQL_ERROR` | `HY004` | nothing installed; statement unchanged |
| `SQLGetTypeInfoW` | sidecar-backed, `SQL_ALL_TYPES`, ODBC 3.x | `SQL_SUCCESS` | — | 19 columns; 15 rows (12 + 91/92/93); row count `-1`; `request get_type_info` in the report |
| `SQLGetTypeInfoW` | sidecar-backed, `SQL_ALL_TYPES`, ODBC 2.x | `SQL_SUCCESS` | — | 19 columns; 15 rows (12 + 9/10/11); approximate-numeric `COLUMN_SIZE` 24/53; no host remap |
| `SQLGetTypeInfoW` | sidecar-backed, `type-info-distinct`, >500 rows | `SQL_SUCCESS` | — | driver-specific code present; `SQLFetch` sends `FetchRequest`; backend rows installed |
| `SQLGetTypeInfoW` | sidecar-backed, 101/-80/144/6/-6 | `SQL_SUCCESS` | — | 19 columns; zero rows; row count `0` |
| `SQLGetTypeInfoW` | sidecar-backed, 9999 | `SQL_ERROR` | `HY004` | backend rejection; prepared state preserved |
| `SQLGetTypeInfoW` | sidecar-backed, `type-info-fail` | `SQL_ERROR` | backend SQLSTATE (e.g. `HY000`) | mapped diagnostic; prepared state preserved |
| `SQLGetTypeInfoW` | sidecar-backed, `type-info-no-result` | `SQL_ERROR` | `HY000` | local state cleared |
| `SQLGetTypeInfoW` | sidecar-backed, `type-info-malformed-page` | `SQL_ERROR` | `HY000` | local state cleared |
| `SQLGetTypeInfoW` | sidecar-backed, timeout | `SQL_ERROR` | `HYT00` | local state cleared |
| `SQLGetTypeInfoW` | sidecar-backed, in-flight cancel | `SQL_ERROR` | `HY008` | local state cleared |
| `SQLGetTypeInfoW` | sidecar-backed, transport failure | `SQL_ERROR` | `08S01` | sidecar shut down |
| `SQLGetTypeInfoW` | sidecar-backed, warning reply | `SQL_SUCCESS_WITH_INFO` | reply warning | catalog installed; warning diagnostic |
| `SQLGetTypeInfoW` | open cursor, `DataType` 9999 | `SQL_ERROR` | `24000` | open cursor untouched (still 2 columns) |
| `SQLGetTypeInfoW` | open cursor, `SQL_ALL_TYPES` | `SQL_ERROR` | `24000` | open cursor untouched |
| `SQLExecute` | after `SQLPrepare` then a successful wide call and `SQLCloseCursor` | `SQL_ERROR` | `HY010` | nothing executed |
| `SQLGetTypeInfo` (ANSI) | `SQL_ALL_TYPES`, same capability state | `SQL_SUCCESS` | — | identical 19 columns and rows to the wide call |
| `SQLNumResultCols` | after a successful wide call | `SQL_SUCCESS` | — | 19 |
| `SQLDescribeCol` | column 1 after a successful wide call | `SQL_SUCCESS` | — | `TYPE_NAME`, type 12, size 128, `SQL_NO_NULLS` |
| `SQLDescribeCol` | column 2 after a successful wide call | `SQL_SUCCESS` | — | `DATA_TYPE`, type 5, `SQL_NO_NULLS` |
| `SQLDescribeCol` | column 3 after a successful wide call | `SQL_SUCCESS` | — | `COLUMN_SIZE`, type 4, `SQL_NULLABLE` |
| `SQLColAttribute` | column 2 `SQL_DESC_CONCISE_TYPE` | `SQL_SUCCESS` | — | 5 |
| `SQLColAttribute` | column 1 `SQL_DESC_COUNT` | `SQL_SUCCESS` | — | 19 |
| `SQLGetData` | column 1, `SQL_C_CHAR`, fallback row 1 | `SQL_SUCCESS` | — | indicator 8, `wvarchar\0` |
| `SQLGetData` | column 1, `SQL_C_WCHAR`, fallback row 1 | `SQL_SUCCESS` | — | indicator 16, UTF-16LE `wvarchar` |
| `SQLRowCount` | after `SQL_ALL_TYPES` | `SQL_SUCCESS` | — | `-1` |
| `SQLRowCount` | after a valid unsupported type | `SQL_SUCCESS` | — | `0` |
| `SQLGetFunctions` | id 47 | `SQL_SUCCESS` | — | `SQL_TRUE` |
| `SQLGetTypeInfoW` | null / DBC-as-STMT / freed STMT / post-disconnect | `SQL_INVALID_HANDLE` | — | no diagnostic |

## Test plan

### `sdk/abi-tests/tests/catalog_type_info.rs::get_type_info_w_through_the_dll`

Mirror `get_type_info_through_the_dll` (line 14) for the assertions and the
setup/cleanup of `tables_w_through_the_dll` for handle lifetime. Add:

- `type GetTypeInfoWFn = unsafe extern "system" fn(SqlHandle, i16) -> SqlReturn;`
  — identical to the existing `GetTypeInfoFn` — and resolve
  `b"SQLGetTypeInfoW\0"`. The symbol is added to
  `sdk/abi-tests/exported-symbols.txt` beside `"SQLGetTypeInfo"`.
- Reuse the existing `AllocHandleFn`, `FreeHandleFn`, `SetEnvAttrFn`,
  `GetDiagRecFn`, `DriverConnectFn`, `DisconnectFn`, `GetTypeInfoFn` (ANSI,
  for parity), `NumResultColsFn`, `DescribeColFn`, `ColAttributeFn`,
  `FetchFn`, `GetDataFn`, `CloseCursorFn`, `RowCountFn`, `ExecDirectFn`,
  `PrepareFn`, `ExecuteFn`, `GetFunctionsFn`, `SetStmtAttrFn`, and
  `FetchScrollFn`; reuse `wide(...)` and `diagnostic_state(...)`.
- The test runs twice or in two halves: the **fallback** steps (1-10) with
  `EnvGuard` setting `MOCK_SIDECAR_TYPE_INFO=0` and asserting the report has no
  `request get_type_info`; the **sidecar-backed** steps (11-24) against the
  mock default with `EnvGuard` setting `MOCK_SIDECAR_REPORT` to a temp file and
  `MOCK_SIDECAR_MODE` per mode (clearing both at cleanup). Reuse the
  `EnvGuard`/`DriverConfigFixture::with_sidecar` pattern of
  `catalog_procedures_privileges.rs`.

Setup: allocate the ENV, set `SQL_ATTR_ODBC_VERSION` to 3 (and to 2 for the
ODBC 2.x step), allocate the DBC, `SQLDriverConnect` with `DSN=mock;`
(`SQL_NTS` -3, 128-byte output), allocate one STMT.

Fallback (`MOCK_SIDECAR_TYPE_INFO=0`):

1. **All types.** `SQLGetTypeInfoW(stmt, 0)` -> `SQL_SUCCESS`;
   `SQLNumResultCols` 19; fetch 18 rows, reading column 2 with
   `SQL_C_SLONG` and asserting the `DATA_TYPE` sequence
   `[-9, -8, -7, -5, -3, 1, 3, 4, 5, 7, 8, 9, 10, 11, 12, 91, 92, 93]`; on the
   first row read column 1 with `SQL_C_CHAR` -> indicator 9 and `wvarchar\0`;
   the nineteenth `SQLFetch` is `SQL_NO_DATA`; `SQLRowCount` `-1`; ANSI
   `SQLGetDiagRec(stmt, 1, ...)` is `SQL_NO_DATA` (diagnostics cleared);
   `SQLCloseCursor` `SQL_SUCCESS`; the report has no `request get_type_info`.
2. **Basic type.** `SQLGetTypeInfoW(stmt, 4)` -> `SQL_SUCCESS`; 19 columns;
   one row, column 1 `integer`, column 2 `4`; `SQLFetch` then `SQL_NO_DATA`;
   row count `-1`; close.
3. **Valid but unsupported.** `SQLGetTypeInfoW(stmt, 101)` ->
   `SQL_SUCCESS`; 19 columns; `SQLFetch` `SQL_NO_DATA`; `SQLRowCount` `0`;
   close. (Optionally repeat with `SQL_LONGVARBINARY` -4, another valid
   unsupported code.)
4. **Invalid type.** Idle statement, `SQLGetTypeInfoW(stmt, 9999)` ->
   `SQL_ERROR`, `diagnostic_state` `HY004`; `SQLNumResultCols` -> `SQL_ERROR`
   (nothing installed), `diagnostic_state` `HY010`; then `SQLGetTypeInfoW(stmt,
   0)` -> `SQL_SUCCESS` (the invalid call left the statement usable); close.
5. **Open cursor precedes type validation.** ANSI `SQLExecDirect` the
   two-column select (`select customer_id, name from customers order by
   customer_id`, `SQL_NTS`) -> `SQL_SUCCESS` (cursor open, nothing fetched);
   `SQLGetTypeInfoW(stmt, 9999)` -> `SQL_ERROR`, `diagnostic_state` `24000`
   (not `HY004`); `SQLNumResultCols` still 2; repeat with `0` ->
   `SQL_ERROR`/`24000`; `SQLCloseCursor` -> `SQL_SUCCESS`.
6. **Prepared state cleared.** ANSI `SQLPrepare` the credit-limit select
   (`select credit_limit from customers order by customer_id`, `SQL_NTS`) ->
   `SQL_SUCCESS`; `SQLGetTypeInfoW(stmt, 0)` -> `SQL_SUCCESS`;
   `SQLCloseCursor` -> `SQL_SUCCESS`; `SQLExecute` -> `SQL_ERROR`,
   `diagnostic_state` `HY010`.
7. **ANSI parity.** ANSI `SQLGetTypeInfo(stmt, 0)` -> `SQL_SUCCESS`;
   `SQLNumResultCols` 19; read the same `DATA_TYPE` sequence and the first
   `TYPE_NAME`; assert equality with step 1; close.
8. **Result metadata and wide access.** `SQLGetTypeInfoW(stmt, 0)` ->
   `SQL_SUCCESS`; `SQLNumResultCols` 19; `SQLDescribeCol` column 1 ->
   `TYPE_NAME`, data type 12 (`SQL_VARCHAR`), size 128, `SQL_NO_NULLS`;
   column 2 -> `DATA_TYPE`, type 5 (`SQL_SMALLINT`), `SQL_NO_NULLS`;
   column 3 -> `COLUMN_SIZE`, type 4 (`SQL_INTEGER`), `SQL_NULLABLE`; `SQLColAttribute` column 2 `SQL_DESC_CONCISE_TYPE` -> 5;
   column 1 `SQL_DESC_COUNT` -> 19; `SQLFetch`; `SQLGetData(1, SQL_C_WCHAR)`
   -> indicator 16 and UTF-16LE `wvarchar` (proving wide access is a C target,
   not a wider result set); close. Do not assert `SQL_VARCHAR` became
   `SQL_WVARCHAR`.
9. **Function id.** ANSI `SQLGetFunctions(dbc, 47, &mut supported)` ->
   `SQL_SUCCESS`, `supported == SQL_TRUE`; the id is shared by both symbols.
   (The `set_bits == 38` bitmap invariant is pinned by
   `test-harness/tests/connection_get_functions.rs`, not re-asserted here.)
10. **Invalid handles.** `SQLGetTypeInfoW(null, 0)` -> `SQL_INVALID_HANDLE`;
    `SQLGetTypeInfoW(dbc, 0)` (a DBC token passed as a statement handle) ->
    `SQL_INVALID_HANDLE`; allocate a second STMT, `SQLFreeHandle(STMT, ...)`
    -> `SQL_SUCCESS`, then call -> `SQL_INVALID_HANDLE`; finally
    `SQLDisconnect` the DBC and call on the still-live first STMT ->
    `SQL_INVALID_HANDLE`. No diagnostic is posted; these handles are invalid,
    so `SQLGetDiagRec` cannot read one.

Sidecar-backed (mock default, `supports_type_info` true; clear
`MOCK_SIDECAR_TYPE_INFO`):

11. **ODBC 3.x table.** `SQLGetTypeInfoW(stmt, 0)` -> `SQL_SUCCESS`; 19
    columns; 15 rows (12 non-datetime + 91/92/93) installed verbatim; row
    count `-1`; close; the report contains `request get_type_info`.
12. **ODBC 2.x table.** Set `SQL_ATTR_ODBC_VERSION` to 2 before allocating
    the DBC; `SQLGetTypeInfoW(stmt, 0)` -> `SQL_SUCCESS`; 15 rows (12 + 9/10/11);
    `SQL_REAL` `COLUMN_SIZE` 24 and `SQL_FLOAT`/`SQL_DOUBLE` 53 (no host
    remap); close.
13. **Distinct multi-page table.** `MOCK_SIDECAR_MODE=type-info-distinct`:
    `SQLGetTypeInfoW(stmt, 0)` -> `SQL_SUCCESS`; the driver-specific code and
    >500 rows; `SQLFetch` past the first page sends `FetchRequest` and returns
    the remaining rows; row count `-1`; the report has `request get_type_info`
    and `request fetch`.
14. **Valid-unsupported codes.** 101, -80, 144, 6, -6 each -> `SQL_SUCCESS`;
    19 columns; zero rows; row count `0`.
15. **Invalid type.** 9999 -> `SQL_ERROR`/`HY004` from the backend; a prepared
    statement stays prepared (a following `SQLExecute` is not `HY010` solely
    because of the rejected call).
16. **Backend failure.** `MOCK_SIDECAR_MODE=type-info-fail`: prepare, call ->
    `SQL_ERROR` with the backend SQLSTATE; prepared state preserved;
    `SQLNumResultCols` still reports the prepared count.
17. **Missing `Result`.** `MOCK_SIDECAR_MODE=type-info-no-result`:
    `SQL_ERROR`/`HY000`; local state cleared (`SQLExecute` -> `HY010`).
18. **Malformed page.** `MOCK_SIDECAR_MODE=type-info-malformed-page`:
    `SQL_ERROR`/`HY000`; local state cleared.
19. **Timeout.** `SQL_ATTR_QUERY_TIMEOUT` set to 1 with
    `MOCK_SIDECAR_MODE=hang-get-type-info`: `SQL_ERROR`/`HYT00`; local state
    cleared; the session stays usable.
20. **Cancel.** `MOCK_SIDECAR_MODE=cancel-get-type-info` and issue
    `SQLCancel`; the in-flight call returns `SQL_ERROR`/`HY008`; local state
    cleared.
21. **Transport failure.** `MOCK_SIDECAR_MODE=die-after-connect`:
    `SQL_ERROR`/`08S01`; the sidecar is shut down.
22. **Static cursor and bookmarks.** `MOCK_SIDECAR_MODE=type-info-static`:
    set `SQL_ATTR_CURSOR_TYPE` static and `SQL_ATTR_USE_BOOKMARKS` on;
    `SQLGetTypeInfoW` opens the snapshot; `SQLFetchScroll(SQL_FETCH_BOOKMARK)`
    positions from a `Row.bookmark`; column 0 reads the bookmark.
23. **Warning reply.** `MOCK_SIDECAR_MODE=type-info-warn`:
    `SQL_SUCCESS_WITH_INFO` with the diagnostic; the catalog is installed.
24. **ANSI parity.** ANSI `SQLGetTypeInfo(stmt, 0)` in the same capability
    state sends the identical `GetTypeInfoRequest` and installs the identical
    19 columns and rows; close.

Cleanup: free the live statement only before disconnect (after disconnect the
handle is already invalid), free the DBC and ENV under the config lock, remove
`FLEX_ODBC_CONFIG`, and clear `MOCK_SIDECAR_TYPE_INFO`, `MOCK_SIDECAR_MODE`,
and `MOCK_SIDECAR_REPORT` via the `EnvGuard`. Mirror
`tables_w_through_the_dll`'s cleanup order.

### Unit tests

None required. The fallback's 18 rows, the 19 columns and their types, the
ordering, the empty-result rule, and `HY004` are already pinned by the
`type_info.rs` tests
(`all_types_returns_the_nineteen_columns_and_eighteen_ordered_rows`,
`the_column_types_follow_the_reference`,
`a_basic_type_returns_only_its_own_row`,
`the_approximate_numeric_rows_report_binary_precision`,
`a_valid_unsupported_type_returns_an_empty_result_set`,
`an_invalid_type_is_rejected`,
`the_timestamp_rows_report_the_datetime_family_and_subcode`). The wide export
adds no new helper, so no new unit test is needed. If implementation needs a
new helper, the fixture is frozen: stop and route it through the architect.

### ANSI tests this spec mirrors

- `sdk/abi-tests/tests/catalog_type_info.rs::get_type_info_through_the_dll`
  (the 19-column catalog, the 18 fallback rows, the first-row `wvarchar`, the
  basic type, the valid-unsupported empty result, `HY004`, the open-cursor
  gate, and the invalid handles through the DLL).
- `test-harness/tests/statement_get_type_info.rs::statement_get_type_info`
  (the full catalog IRD metadata, the fallback and sidecar-backed tables, the
  empty result set, the invalid type, the prepared-state clearing, and the
  invalid handles through the host); the ADR 0026 Slice 1 test plan in
  `docs/test-specs/phase-4/sql-get-type-info.md` lists the sidecar-backed
  scenarios the wide form shares.
- Captured replay scenarios (unchanged): `get_type_info_all_types`,
  `get_type_info_integer`, `get_type_info_decimal`, `get_type_info_double`,
  `get_type_info_bit`, `get_type_info_varchar`, `get_type_info_wvarchar`,
  `get_type_info_timestamp`, `get_type_info_unknown_type`,
  `get_type_info_invalid_type`, `get_type_info_after_disconnect`,
  `get_type_info_with_open_cursor`, `get_type_info_after_prepare`,
  `get_type_info_then_metadata`, `get_type_info_then_fetch`, plus the `dm`
  scenario `get_type_info_null_handle`.

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, `SUPPORTED_CALLS`,
  and `KNOWN_CALLS` are unchanged; the replay runner keeps driving ANSI
  `SQLGetTypeInfo` only.
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). The
  `replayable_scenarios_are_the_expected_set` list is unchanged.
- Every existing `get_type_info_*` scenario keeps its outcome: the fifteen
  flex/portable ones replay green in both capability states (fallback with
  `MOCK_SIDECAR_TYPE_INFO=0`, sidecar-backed with the mock default), and
  `get_type_info_null_handle` stays `dm` and is never replayed.
  `SQLGetTypeInfoW` does not touch the capture or the ANSI result. The ADR
  0026 Slice 1 spec revision changes no scenario, `REQUIRED_SCENARIOS` entry,
  golden-list entry, or baseline.
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `set_env_attr_invalid_attribute`, `connect_empty_connection_string`, and
  `diag_rec_iteration` are unchanged.
- The Power BI Import fixture probes `SQLGetTypeInfo` (ANSI) in that fixture's
  `knownMissingFunctions`
  (`test-data/power-bi/import/power-bi-import.json` line 17), not as a
  data-session replay step (`docs/archive/deferred.md`, 2026-12-02), so the wide form
  does not enter the flex/portable set with this change. When `SQLGetTypeInfo`
  is available to the simulator, that fixture entry stays a known-missing
  probe until the simulator's wide/ANSI mapping is extended; this spec does
  not change it.
- Per-scenario outcome table (all rows are ABI scenarios, not
  `ScenarioDefinition`s, so none enters the replay set; each must pass its ABI
  step when implemented). The fallback rows (1-10) run with
  `MOCK_SIDECAR_TYPE_INFO=0`; the sidecar-backed rows (11-24) run against the
  mock default:

| Scenario | Replay set membership | Outcome |
|---|---|---|
| `get_type_info_w_all_types` | none | ABI green required (step 1, fallback) |
| `get_type_info_w_basic_type` | none | ABI green required (step 2, fallback) |
| `get_type_info_w_valid_unsupported_type` | none | ABI green required (step 3, fallback) |
| `get_type_info_w_invalid_type` | none | ABI green required (step 4, fallback) |
| `get_type_info_w_open_cursor` | none | ABI green required (step 5, both paths) |
| `get_type_info_w_clears_prepared_state` | none | ABI green required (step 6, fallback) |
| `get_type_info_w_matches_ansi` | none | ABI green required (step 7, fallback) |
| `get_type_info_w_result_metadata` | none | ABI green required (step 8, fallback) |
| `get_type_info_w_get_functions_id` | none | ABI green required (step 9) |
| `get_type_info_w_invalid_handles` | none (`dm`-reference-only) | ABI green required (step 10) |
| `get_type_info_w_sidecar_odbc3` | none | ABI green required (step 11) |
| `get_type_info_w_sidecar_odbc2` | none | ABI green required (step 12) |
| `get_type_info_w_sidecar_distinct_multipage` | none | ABI green required (step 13) |
| `get_type_info_w_sidecar_valid_unsupported` | none | ABI green required (step 14) |
| `get_type_info_w_sidecar_invalid_type` | none | ABI green required (step 15) |
| `get_type_info_w_sidecar_failure` | none | ABI green required (step 16) |
| `get_type_info_w_sidecar_missing_result` | none | ABI green required (step 17) |
| `get_type_info_w_sidecar_malformed_page` | none | ABI green required (step 18) |
| `get_type_info_w_sidecar_timeout` | none | ABI green required (step 19) |
| `get_type_info_w_sidecar_cancel` | none | ABI green required (step 20) |
| `get_type_info_w_sidecar_transport` | none | ABI green required (step 21) |
| `get_type_info_w_sidecar_static_bookmarks` | none | ABI green required (step 22) |
| `get_type_info_w_sidecar_success_with_info` | none | ABI green required (step 23) |
| `get_type_info_w_sidecar_matches_ansi` | none | ABI green required (step 24) |

- Assertions: direct `assert_eq!` in the ABI test for the return code, the
  `SQLNumResultCols`/`SQLFetch`/`SQLGetData`/`SQLRowCount` result shape, the
  `SQLDescribeCol`/`SQLColAttribute` metadata, the `SQLGetFunctions` answer,
  the report lines (`request get_type_info`, `request fetch`, no request in
  the fallback), and untouched state; `diagnostic_state` for `HY004`, `24000`,
  `HY000`, `HYT00`, `HY008`, `08S01`, and `HY010` (on the following
  `SQLExecute`). No `step_matches` changes.

## Shared-file updates (coder)

Counts are relative to this branch's base (694d68d, `SQLTablesW` landed), so
recompute against merged `main` if `SQLColumnsW` (PR #98) has landed first.
**The base is what counts: run `git merge-base --is-ancestor 8b7dbfd HEAD`
before starting.** If it succeeds, `SQLColumnsW` is already in the base and
every "N -> N+1" below shifts by one (export count 47 -> 48, ABI tests
30 -> 31, wide entrypoints eleven -> twelve, wide-id list gains 40). If it
fails, the numbers below are exact. Do not guess: the shared
`sdk/abi-tests/exported-symbols.txt` list and the actual DLL export table must
agree, verified by counting rather than by trusting this paragraph.

- `sdk/src/odbc/ffi/mod.rs`: add `SQLGetTypeInfoW` to the `statement`
  re-export list beside `SQLGetTypeInfo` (lines 32-37).
- `sdk/abi-tests/exported-symbols.txt`: add `"SQLGetTypeInfoW"` beside
  `"SQLGetTypeInfo"`. `sdk/abi-tests/tests/export_table.rs` compares the actual
  DLL export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` then covers the
  symbol. Add
  `type GetTypeInfoWFn = unsafe extern "system" fn(SqlHandle, i16) -> SqlReturn;`
  (identical to `GetTypeInfoFn`) and `get_type_info_w_through_the_dll`.
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/developer/conformance-matrix.md`: title "the 46 exports" -> "the 47 exports"
  (line 1); add a `SQLGetTypeInfoW` row after `SQLGetTypeInfo` (line 56) with:
  no wide arguments (identical `(SQLHSTMT, SQLSMALLINT)` signature), the
  identical 19-column result set with `SQL_VARCHAR` character columns, the
  fallback's `SQL_ALL_TYPES` 18 rows in `DATA_TYPE` order (and the
  sidecar-backed backend table when `supports_type_info` is advertised), the
  valid-unsupported empty result with row count 0, `HY004` for an invalid type
  with the statement unchanged (fallback) or the backend rejection
  (sidecar-backed), the open-cursor `24000` gate before type validation, the
  cleared prepared state (`SQLExecute` -> `HY010`), the execute row-count rule,
  and wide access via `SQL_C_WCHAR`; reference-derived, ABI
  `get_type_info_w_through_the_dll`. Extend the no-capture note (lines 95-102)
  from ten to eleven wide entrypoints and name `SQLGetTypeInfoW`; state that it
  has no `SQLWCHAR` argument and installs the identical result set.
- `docs/handoff.md`: "46 exports" -> 47 (line 29); add `SQLGetTypeInfoW` to the
  surface list (line 33) and to both wide lists (lines 37 and 39-41); change
  "ten Phase 5 wide entrypoints" to eleven. The replay counts (213 passed, 3
  pending, 0 failed) are unchanged. Replace the generic "the remaining wide
  entrypoints remain" (line 42) with the accurate class — the wide attribute
  forms (`SQLSetStmtAttrW`, `SQLGetStmtAttrW`, `SQLSetConnectAttrW`,
  `SQLGetConnectAttrW`) and other reference W-list functions — because
  `SQLGetTypeInfoW` is the last wide catalog/metadata function, not the last
  wide export.
- `DEVELOPMENT.md`: "the 46 exports" -> 47 (line 176); the ABI test row `29`
  -> `30` (line 145); mention `SQLGetTypeInfoW` beside `SQLGetTypeInfo` in the
  module notes (lines 51-53 and the `odbc/type_info.rs` sentence at 58-63).
- `docs/archive/roadmap.md`: Phase 5 ledger line (line 713) — add `SQLGetTypeInfoW` to
  the landed wide list. **Scope correction:** `SQLGetTypeInfoW` is the last wide
  **catalog/metadata** function, NOT the last wide export overall; the
  reference's W-list also includes `SQLSetStmtAttrW`, `SQLGetStmtAttrW`,
  `SQLSetConnectAttrW`, `SQLGetConnectAttrW`, and others not yet implemented
  (Phase 5 scope is "Attributes and wide entrypoints"). Replace "the remaining
  wide entrypoints remain" with wording that names the remaining wide attribute
  forms and others.
- `sdk/src/odbc/functions.rs`: **no change.** `SQL_API_SQLGETTYPEINFO` (47)
  covers both symbols and is already `true`; the supported-id count (36) and
  the bitmap are unchanged.
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 38)`. Update the comment (lines 142-145): "47 exported
  symbols over 36 supported ids (the eleven W symbols share ids 6, 7, 8, 11,
  19, 41, 45, 47, 54, 1010, and 1011)". Id 47 is a new shared id; if
  `SQLColumnsW` (id 40) has merged, the list is the architect's twelve (6, 7,
  8, 11, 19, 40, 41, 45, 47, 54, 1010, 1011) and the export count is 48.
- `sdk/src/odbc/ffi/statement/catalog.rs`: `SQLGetTypeInfoW` lives beside the
  ANSI entrypoint. Keep **its own** `guard_with_handle` (c6ed444); factor the
  body into an unguarded helper taking `(statement_handle, data_type)` if
  desired. Same handle/connection/diagnostics/cursor/type/install order; no
  length checks. ADR 0026 Slice 1 changes the shared body once (capability
  gate, `GetTypeInfoRequest`, unmapped install, state rules) for both forms;
  the wide form adds no width-specific protocol.
- `.claude/rules/odbc-behavior.md` (outside this spec's edit scope; describe
  only): the `SQLGetTypeInfo` paragraph ends "The wide entrypoint is Phase 5."
  Replace it with `SQLGetTypeInfoW` (identical `(SQLHSTMT, SQLSMALLINT)`
  signature and no wide arguments, the identical 19-column result set with
  `SQL_VARCHAR` character columns, Unicode access via `SQL_C_WCHAR` in
  `SQLGetData`/`SQLBindCol`). The file says ten wide entrypoints in two places
  (lines 30-33 and 363-364); make that eleven and add 47 to the wide-id list.
  Do not read the file separately; edit by exact string from Grep context and
  route it through the architect if the coder does not own it.

## Conflicts / pending

- **Documented reference gap: the W result-set column types.** The function page
  is silent on whether a wide `SQLGetTypeInfo` returns `SQL_VARCHAR` or
  `SQL_WVARCHAR` character columns. The host keeps the ANSI `SQL_VARCHAR`
  columns, following the wide-catalog precedent (`SQLTablesW`,
  `SQLColumnsW`) and the rule that Unicode access is a `SQL_C_WCHAR` target, not
  a different entrypoint. This is a documented gap, not a capture conflict; no
  blocking question for the architect.
- **No SQL Server capture exists** for `SQLGetTypeInfoW`; the ANSI
  `get_type_info_*` captures and the direct-FFI ABI test are the only oracle.
  The capture-based replay set is unchanged.
- **`SQLGetTypeInfo` is capability-gated (ADR 0026), shared by the wide form.**
  With `HelloResponse.supports_type_info` false/absent the call is host-local
  (no frame, no rejection/transport path); with the bit true the host sends
  `GetTypeInfoRequest` and the backend owns the rows, filtering, ordering,
  version family, and rejection SQLSTATEs. The fallback remains until Slice 2;
  the fallback assertions run with `MOCK_SIDECAR_TYPE_INFO=0` and the
  sidecar-backed assertions against the mock default. This spec's earlier
  "host-local, no sidecar state testable" note applied before Slice 1.
- **The `HY010` in the prepared-state scenario is `SQLExecute`'s.** The
  reference's `HY010` row (async/streamed parameters) is unreachable through
  this function; the spec reads the following `SQLExecute`'s `HY010` to prove
  the prepared state was cleared, exactly as the ANSI capture
  `get_type_info_after_prepare` does.
- **The reference's `01S02`/`HYC00` rows are unreachable here.** They describe
  statement-attribute substitution and cursor/bookmark combinations that this
  host-local catalog function never evaluates; no test stages them.
- **`SQLGetTypeInfoW` is not the last wide export.** The roadmap/handoff
  wording must name the remaining wide attribute forms and others rather than
  claim the wide surface is complete. This is a documentation-scope item, not a
  behavior conflict.
