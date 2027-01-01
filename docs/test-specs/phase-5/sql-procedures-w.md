# SQLProceduresW (Phase 5)

## Reference

- [SQLProcedures function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprocedures-function?view=sql-server-ver17)
  (fetched 2026-12-06; source of the digest: the Summary, the Syntax block,
  all three arguments and their `NameLength` rules, the literal-catalog versus
  search-pattern sentences, the Returns line, the complete
  Diagnostics/SQLSTATE table, and the Comments on the ordering, the renames,
  and the eight-column result set)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  (fetched 2026-12-06; states count-of-characters vs count-of-bytes, defines
  count-of-characters as WCHAR (16-bit words) for Unicode functions, and lists
  `SQLProcedures` among the functions with ANSI and W versions)
- Windows SDK `um/sql.h` (10.0.26100.0) for `SQLWCHAR` (16-bit on Windows),
  `SQLSMALLINT`, `SQLRETURN`, and `SQL_NTS`; `um/sqlext.h` for the catalog
  SQLSTATEs and the `SQL_PT_UNKNOWN` (0), `SQL_PT_PROCEDURE` (1), and
  `SQL_PT_FUNCTION` (2) `PROCEDURE_TYPE` constants.

This is a **reference-derived spec**. There is no SQL Server capture for the
wide entrypoint: the SQL Server ANSI driver exports no W entrypoint, CI has no
SQL Server, and `SQLProcedures` is a sidecar-backed catalog function whose
captured rows are SQL-Server-specific. No `ScenarioDefinition` is added and
`test-data/expected/function-baselines.json`, `REQUIRED_SCENARIOS`, and
`test-data/expected/*` are unchanged. The precedents are
`docs/test-specs/phase-5/sql-procedures.md` (the landed ANSI behavior this form
mirrors), `docs/test-specs/phase-5/sql-statistics-w.md` (the closest, most
recent reference-derived wide catalog spec and the spec shape), and
`docs/test-specs/phase-5/sql-primary-keys-w.md` / `sql-foreign-keys-w.md` /
`sql-tables-w.md` (`read_wide_filter`, `SQLWCHAR`-counted `NameLength`, null
vs empty, the open-cursor gate). The test of record is the direct-FFI ABI test
`procedures_w_through_the_dll`; the capture-based replay set is unchanged.

The target is `SQLProceduresW` only (D18). The ANSI `SQLProcedures` is landed on
`main` (PR #141, commit `bb609a4`; `sdk/src/odbc/ffi/statement.rs`, shared body
`procedures` at line 3045, ANSI export at line 3145) and is the behavioral
template: it validates the handle and connection, runs the open-cursor gate,
reads the three filters left to right, forwards them in a `get_procedures`
request (envelope field 31), and installs the reply's eight-column `Result` and
first `Page`. The wide form changes only the boundary: the three name pointers
are `SQLWCHAR *` (UTF-16LE) and `NameLength1..3` count `SQLWCHAR` (16-bit)
units. No protocol frame or request field is added and the sidecar is unaware
of the width.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Summary

**SQLProcedures** returns the list of procedure names stored in a specific data source. *Procedure* is a generic term used to describe an *executable object*, or a named entity that can be invoked using input and output parameters. For more information on procedures, see the [Procedures](../develop-app/procedures-odbc).

### Syntax

```cpp
SQLRETURN SQLProcedures(
     SQLHSTMT       StatementHandle,
     SQLCHAR *      CatalogName,
     SQLSMALLINT    NameLength1,
     SQLCHAR *      SchemaName,
     SQLSMALLINT    NameLength2,
     SQLCHAR *      ProcName,
     SQLSMALLINT    NameLength3);
```

The wide form `SQLProceduresW` substitutes `SQLWCHAR *` for each of the three
name pointers; the three `NameLength` arguments stay `SQLSMALLINT` and count
`SQLWCHAR` units (see "Unicode argument units").

### Arguments

*StatementHandle* [Input] Statement handle.

*CatalogName* [Input] Procedure catalog. If a driver supports catalogs for some
tables but not for others, such as when the driver retrieves data from
different DBMSs, an empty string ("") denotes those tables that do not have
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

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING, SQL\_ERROR, or
SQL\_INVALID\_HANDLE.

### SQLSTATE (Diagnostics)

When **SQLProcedures** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLProcedures** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL\_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL\_NO\_DATA, and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL\_NO\_DATA. A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back due to a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | The SQL\_ATTR\_METADATA\_ID statement attribute was set to SQL\_TRUE, the *CatalogName* argument was a null pointer, and the SQL\_CATALOG\_NAME *InfoType* returns that catalog names are supported. (DM) The SQL\_ATTR\_METADATA\_ID statement attribute was set to SQL\_TRUE, and the *SchemaName* or *ProcName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the name length arguments was less than 0 but not equal to SQL\_NTS. The value of one of the name length arguments exceeded the maximum length value for the corresponding name. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | A procedure catalog was specified, and the driver or data source does not support catalogs. A procedure schema was specified, and the driver or data source does not support schemas. A string search pattern was specified for the procedure schema or procedure name, and the data source does not support search patterns for one or more of those arguments. The combination of the current settings of the SQL\_ATTR\_CONCURRENCY and SQL\_ATTR\_CURSOR\_TYPE statement attributes was not supported by the driver or data source. The SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_VARIABLE, and the SQL\_ATTR\_CURSOR\_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the requested result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support this function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Comments (ordering, renames, result set)

**SQLProcedures** lists all procedures in the requested range. A user may or
may not have permission to execute any of these procedures. To check
accessibility, an application can call **SQLGetInfo** and check the
SQL\_ACCESSIBLE\_PROCEDURES information value. Otherwise, the application must
be able to handle a situation where the user selects a procedure that it
cannot execute. For information about how this information might be used, see
[Procedures](../develop-app/procedures-odbc).

**SQLProcedures** returns the results as a standard result set, ordered by
PROCEDURE\_CAT, PROCEDURE\_SCHEMA, and PROCEDURE\_NAME.

The following columns have been renamed for ODBC 3\*.x\*. The column name
changes do not affect backward compatibility because applications bind by
column number.

| ODBC 2.0 column | ODBC 3\*.x\* column |
| --- | --- |
| PROCEDURE\_QUALIFIER | PROCEDURE\_CAT |
| PROCEDURE \_OWNER | PROCEDURE \_SCHEM |

The *SchemaName* and *ProcName* arguments accept search patterns. For more
information about valid search patterns, see [Pattern Value
Arguments](../develop-app/pattern-value-arguments).

The following table lists the columns in the result set. Additional columns
beyond column 8 (PROCEDURE\_TYPE) can be defined by the driver. An application
should gain access to driver-specific columns by counting down from the end of
the result set rather than specifying an explicit ordinal position. For more
information, see [Data Returned by Catalog
Functions](../develop-app/data-returned-by-catalog-functions).

| Column name | Column number | Data type | Comments |
| --- | --- | --- | --- |
| PROCEDURE\_CAT (ODBC 2.0) | 1 | Varchar | Procedure catalog identifier; NULL if not applicable to the data source. If a driver supports catalogs for some procedures but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those procedures that do not have catalogs. |
| PROCEDURE\_SCHEM (ODBC 2.0) | 2 | Varchar | Procedure schema identifier; NULL if not applicable to the data source. If a driver supports schemas for some procedures but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those procedures that do not have schemas. |
| PROCEDURE\_NAME (ODBC 2.0) | 3 | Varchar not NULL | Procedure identifier. |
| NUM\_INPUT\_PARAMS (ODBC 2.0) | 4 | N/A | Reserved for future use. Applications should not rely on the data returned in these result columns. |
| NUM\_OUTPUT\_PARAMS (ODBC 2.0) | 5 | N/A | Reserved for future use. Applications should not rely on the data returned in these result columns. |
| NUM\_RESULT\_SETS (ODBC 2.0) | 6 | N/A | Reserved for future use. Applications should not rely on the data returned in these result columns. |
| REMARKS (ODBC 2.0) | 7 | Varchar | A description of the procedure. |
| PROCEDURE\_TYPE (ODBC 2.0) | 8 | Smallint | Defines the procedure type: SQL\_PT\_UNKNOWN: It cannot be determined whether the procedure returns a value. SQL\_PT\_PROCEDURE: The returned object is a procedure; that is, it does not have a return value. SQL\_PT\_FUNCTION: The returned object is a function; that is, it has a return value. |

### Argument rules (from Arguments and Comments)

- **`CatalogName` is a literal value; `SchemaName` and `ProcName` are string
  search patterns.** "*CatalogName* cannot contain a string search pattern."
  The Comments add: "The *SchemaName* and *ProcName* arguments accept search
  patterns."
- **All three names may be null under effective `SQL_FALSE`.** Nothing in the
  Arguments section requires a name pointer; the `HY009` row applies only when
  effective `SQL_ATTR_METADATA_ID` is `SQL_TRUE`.
- **Empty string.** "an empty string ("") denotes those tables that do not have
  catalogs" (`CatalogName`); "an empty string ("") denotes those procedures
  that do not have schemas" (`SchemaName`). For the pattern arguments, `""`
  matches only the empty name.
- **`SQL_ATTR_METADATA_ID` is implemented** at statement and connection scope
  (phase 5; `docs/test-specs/phase-5/sql-attributes.md`), default `SQL_FALSE`.
  "If it is SQL\_FALSE, *CatalogName* is an ordinary argument; it is treated
  literally, and its case is significant" (the same for
  `SchemaName`/`ProcName`); under `SQL_TRUE` all three are identifiers.
- **Result-set order.** "ordered by PROCEDURE\_CAT, PROCEDURE\_SCHEMA, and
  PROCEDURE\_NAME."
- **Result columns.** "Additional columns beyond column 8 (PROCEDURE\_TYPE) can
  be defined by the driver." The eight columns are `PROCEDURE_CAT`,
  `PROCEDURE_SCHEM`, `PROCEDURE_NAME`, `NUM_INPUT_PARAMS`,
  `NUM_OUTPUT_PARAMS`, `NUM_RESULT_SETS`, `REMARKS`, `PROCEDURE_TYPE`, in that
  order.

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

`SQLProcedures` is in that page's list of functions that support both Unicode
(W) and ANSI (A) versions: "**... SQLPrepare** **SQLPrimaryKeys**
**SQLProcedureColumns** **SQLProcedures** ...".

## Resolved decisions

These decisions are reference-derived (there is no capture for the wide
entrypoint) and follow the landed ANSI behavior unless the boundary differs.

### 1. `NameLength1..3` count `SQLWCHAR` units (16-bit words), not bytes

The function page defines each as "Length in characters of
\**CatalogName*/...". The Unicode page says that for "Unicode functions that
always return or take strings or length arguments, the arguments are passed as
count-of-characters", and that "Count-of-characters refers to ... the number of
WCHAR (16-bit words) for UNICODE functions." `SQLProceduresW` takes only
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
  non-null name pointer. The wide form reuses `statement.rs::read_wide_filter`
  -> `strings.rs::read_wide_string`, mirroring the ANSI host's `read_filter`
  path.
- A positive length, including 0, selects exactly that many units without
  scanning.
- `NameLength` is `SQLSMALLINT`, so its largest positive value (32,767) is below
  the host's 524,288-unit cap; the reference's second `HY090` row ("exceeded the
  maximum length") is **unreachable** through this ABI and is not tested. The
  ANSI form has the same property.

### 3. Null pointer vs empty string; no required name

The ANSI host's `read_filter` checks the pointer first:

```rust
if pointer.is_null() {
    return Ok(None);
}
```

so **a null name pointer ignores its `NameLength` entirely**, including a
negative value. A non-null pointer is read with its length: a positive 0 or an
`SQL_NTS` on an empty buffer yields the empty string. Unlike
`SQLPrimaryKeys`/`SQLStatistics`, `SQLProcedures` has **no required name**: all
three may be null, and all-null is the unfiltered list. The wide form reuses
`read_wide_filter` for all three:

- `CatalogName`/`SchemaName`/`ProcName` null -> `None` (unconstrained), length
  ignored.
- A non-null pointer -> `Some(read_wide_string(pointer, i32::from(length)))`,
  with `DriverError::InvalidLength` -> `HY090`.

Semantics in the mock sample catalog: two `dbo` procedures (`usp_customers`,
`usp_orders`), each with a NULL catalog, the `dbo` schema, `NUM_*` `-1`, NULL
`REMARKS`, and `PROCEDURE_TYPE` 2. The catalog is a literal value; the sample
has no catalog, so only a null catalog filter matches. The schema and procedure
names are patterns.

- All three null -> the two sample procedures, not an error.
- `ProcName` empty (`""`, length 0 or `SQL_NTS`) -> only the empty procedure
  name, so zero rows.
- `SchemaName`/`CatalogName` empty -> zero rows in the sample (see "Conflicts /
  pending").
- A null pointer with a negative `NameLength` succeeds (unconstrained); a
  non-null pointer with the same negative length is `HY090`.

### 4. Ordered argument reads

The ANSI operation is evaluated left to right: handle, connection, clear
diagnostics, open-cursor gate, then the three filters, then the environment and
the request. There is no required-name check between them. All length failures
post the same `HY090`, so the relative order among the three length checks is
**not observable**; what is observable is:

- `SQL_INVALID_HANDLE` (null, wrong-type, stale/freed, disconnected) precedes
  everything and carries no diagnostic.
- The open-cursor `24000` check precedes the filter reads, so an open cursor
  with a null filter or a negative length is `24000`, not `HY090`.
- The filter reads precede the `get_env` lookup (`08001`) and the request, so a
  bad length sends no `get_procedures` frame.
- A null argument suppresses its own length error; a bad length on a non-null
  argument still yields `HY090`.

### 5. `HY009` under `SQL_ATTR_METADATA_ID = SQL_TRUE`

The reference's `HY009` row requires effective `SQL_ATTR_METADATA_ID` to be
`SQL_TRUE`. The attribute is implemented at statement and connection scope
(phase 5; the sidecar resolves statement setting, else connection setting, else
`SQL_FALSE`), so this wide fixture's captured `SQL_FALSE` default leaves all
three names nullable; under effective `SQL_TRUE` all three are identifiers and
a null pointer is `HY009` (`CatalogName` included because `SQL_CATALOG_NAME`
returns `"Y"`). Those paths are reference-derived phase-5 scenarios
(`procedures_metadata_id_true_*`, `wide_metadata_id_true_identifier_semantics`).
The wide form mirrors ANSI.

### 6. Cursor state: an open cursor is `24000`, before any state change

The ANSI host checks `handles::lock(&stmt.result).is_some()` after clearing
diagnostics and before reading the filters. The reference's `24000` row covers
both "`SQLFetch` was called" and "`SQLFetch` had not been called"; the host
reports `24000` for any open cursor. The open cursor is not replaced or closed.
The wide form must apply the same check at the same point.

### 7. `SQLDisconnect` leaves a disconnected statement, not `08003`

`SQLDisconnect` invalidates the connection's live statement handles (D1), so a
call on a previously live statement is `SQL_INVALID_HANDLE`, never `08003`.
`08003` is not produced by `SQLProcedures` in any reachable state (a statement
cannot be allocated without an open connection). The wide form inherits this.

### 8. Result-set handling and truncation are unchanged

`SQLProceduresW` writes no application buffer. A successful call installs the
sidecar reply's eight-column `Result` and first `Page` through the same
`install_catalog_result` path as ANSI, so `SQLNumResultCols`, `SQLFetch`,
`SQLGetData`, `SQLBindCol`, `SQLDescribeCol`, `SQLColAttribute`, and
`SQLRowCount` read it exactly as they do after ANSI `SQLProcedures`. The mock's
metadata keeps `PROCEDURE_CAT`/`PROCEDURE_SCHEM`/`PROCEDURE_NAME`
`SQL_WVARCHAR`, `NUM_INPUT_PARAMS`/`NUM_OUTPUT_PARAMS`/`NUM_RESULT_SETS`
`SQL_INTEGER`, `REMARKS` `SQL_VARCHAR`, and `PROCEDURE_TYPE` `SQL_SMALLINT`.
Truncation is a `SQLGetData`/`SQLBindCol` concern, not a `SQLProceduresW`
concern; no `01004` is posted by this function. Later pages are fetched through
the existing `fetch` request keyed by `(connection_id, statement_id)`.

### 9. Sidecar mapping is inherited unchanged

- The request is the existing `GetProceduresRequest` (`catalog`/`schema`/`proc`
  proto3-optional, `max_rows = PAGE_SIZE`) in the `get_procedures = 31` frame;
  the wide form forwards the decoded UTF-16 filters to the same UTF-8 protobuf
  fields the ANSI form fills.
- A sidecar rejection is mapped from the operation reply's `sql_state` (empty ->
  `HY000`); the mock's `procedures-fail` mode mirrors the other catalog
  failures.
- An unexpected response (not an `Operation`) is `HY000`.
- A transport failure is `08S01` and shuts the sidecar down.
- A successful reply installs the catalog result; a failure leaves the statement
  idle (`begin_catalog_call` already cleared the query, prepared state, result,
  and IRD before the request).
- `get_env` failing (environment token missing) is `08001`; this is a defensive
  path and is not staged.

### 10. `SQLGetFunctions` id

`SQL_API_SQLPROCEDURES` is **67** (`sdk/src/odbc/functions.rs`, line 133) and is
already `true`. The wide symbol shares id 67 with the ANSI symbol, exactly as
the other wide symbols share their ANSI ids. The supported bitmap and the
individual answers do not change; only the export count and the wide-id comment
in `test-harness/tests/connection_get_functions.rs` need updating.

### 11. Literal catalog versus pattern schema/procedure is backend-owned

The host forwards the three filters verbatim; the mock owns the matching. The
mock models the sample catalog as NULL, so any non-null `CatalogName` yields
zero rows and the literal-versus-pattern distinction for the catalog cannot be
positively staged. `SchemaName` `d%` and `ProcName` `usp_%`/`usp_customer_`
positively prove the pattern path, and the ABI test asserts those result sets.

## Host behavior contract

`SQLProceduresW` mirrors ANSI `SQLProcedures`; only the three name pointers and
their lengths change. Validation and call order, checked in this order:

1. **Handle.** `guard_with_handle(SQL_HANDLE_STMT, ...)`; null, wrong-type,
   bogus, or stale/freed token -> `SQL_INVALID_HANDLE`, no diagnostic.
2. **Connection.** Resolve the statement's DBC; a disconnected connection ->
   `SQL_INVALID_HANDLE` (the state `SQLDisconnect` leaves behind, D1). Not
   `08003`.
3. **Clear diagnostics** (`stmt.diags.clear()`).
4. **Open cursor.** A result currently installed on the statement ->
   `SQL_ERROR`/`24000`, before reading any filter or changing state.
5. **Read catalog, schema, and proc**, left to right, each with
   `read_wide_filter`: null -> `None`; otherwise `SQL_NTS` scans, a negative
   other than `SQL_NTS` -> `SQL_ERROR`/`HY090` (nothing written, no request),
   a positive length selects that many units. There is no required-name check.
6. **Environment.** Missing environment -> `SQL_ERROR`/`08001` (defensive).
7. **Begin the catalog call**: clear the prepared query, prior result, row
   count, and IRD (`stmt.begin_catalog_call()`).
8. **Request.** Send `GetProceduresRequest { connection_id, statement_id,
   catalog, schema, proc, max_rows: PAGE_SIZE }` through the existing
   `get_procedures` frame; on success install `Result`/first `Page`
   (`install_catalog_result`); map a failure as in resolved decision 9.

The wide form forwards the decoded UTF-16 filters to the same UTF-8 protobuf
fields the ANSI form fills (`catalog`/`schema`/`proc` all optional), so the
backend's literal-catalog/pattern-value semantics and the mock's
`filtered_procedures` are unchanged.

### SQLSTATEs this slice can produce

- **Produced by `SQLProceduresW`:** `HY090` (a non-null name pointer with a
  negative length other than `SQL_NTS`), `24000` (open cursor), and the
  inherited sidecar states `HY000`, `08S01` (plus a backend-supplied state such
  as `HYT00` in the `procedures-fail` mock mode).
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
captured through ANSI `SQLProcedures` (`sql_procedures_*`), and no SQL Server
capture exists for the wide entrypoint. Each row is a host/ABI test scenario,
classified for replay. All rows are exercised in
`sdk/abi-tests/tests/catalog.rs::procedures_w_through_the_dll` (plus
`exports_all_entrypoints` for the export surface).

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `procedures_w_all` | All three filters null return the eight reference columns and both sample procedures in order (`usp_customers`, `usp_orders`), row count `-1`, and clear diagnostics. | none / portable | ABI 1 |
| `procedures_w_matches_ansi` | The wide call installs the same eight columns and the same rows as ANSI `SQLProcedures`. | none / portable | ABI 2 |
| `procedures_w_catalog_forwarded` | Non-null catalog filters (`flex_odbc_test`, `""`, `fl%`) are forwarded and match nothing in the NULL-catalog sample; null is unconstrained. | none / portable | ABI 3 |
| `procedures_w_schema_pattern` | `SchemaName` `dbo` and `d%` match both procedures, `""` and an unknown schema match none, proving a search pattern. | none / portable | ABI 4 |
| `procedures_w_proc_pattern` | `ProcName` `usp_customers`, `usp_%`, and `usp_customer_` select one/two/one; `""` and an unknown name select none. | none / portable | ABI 5 |
| `procedures_w_length_counts_wchar_units` | `ProcName` `usp_customers` with `NameLength3` 13 selects one row, pinning `SQLWCHAR`-unit counting (a byte reading reads `usp_cu...`, zero rows). | none / portable | ABI 6 |
| `procedures_w_empty_string_vs_null` | Null is unconstrained (two rows); `""` (explicit 0 or `SQL_NTS`) matches only the empty name (zero rows) for each filter. | none / portable | ABI 7 |
| `procedures_w_negative_name_length` | Each non-null name pointer with `-5` is `HY090`, installs nothing, and sends no request. | none / portable | ABI 8 |
| `procedures_w_null_pointer_ignores_length` | Null catalog/schema/proc with negative lengths succeed and are unconstrained (two rows). | none / portable | ABI 9 |
| `procedures_w_cursor_state_precedes_length` | An open cursor is `24000` even with a null filter or a negative length, and the cursor is untouched. | none / portable | ABI 10 |
| `procedures_w_clears_prepared_state` | A successful wide catalog call clears the prepared query, so the next `SQLExecute` is `HY010`. | none / portable | ABI 11 |
| `procedures_w_forwards_get_procedures` | A successful call sends one `request get_procedures` frame; a `HY090` call sends none. | none / portable | ABI 12 |
| `procedures_w_sidecar_rejection` | A `procedures-fail` rejection is mapped to its SQLSTATE (`HYT00`). | none / portable | ABI 13 |
| `procedures_w_transport_failure` | A dead sidecar is `08S01`. | none / portable | ABI 14 |
| `procedures_w_get_functions_id` | `SQLGetFunctions` reports id 67 supported for the ANSI/wide pair. | none / portable | ABI 15 |
| `procedures_w_invalid_handles` | Null, DBC-as-STMT, freed, and post-disconnect statements are `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates invalid handles before the driver) | ABI 16 |
| `procedures_w_export_surface` | `SQLProceduresW` is exported and listed in `sdk/abi-tests/exported-symbols.txt`; `exports_all_entrypoints` covers it. | none / portable | ABI surface |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change.

## Expected outcomes

The setup connects with `DSN=mock`; the mock's sample catalog has two `dbo`
procedures ordered by `(NULL catalog, dbo, name)`: `usp_customers` then
`usp_orders`, each with NULL `PROCEDURE_CAT`, `PROCEDURE_SCHEM` `dbo`,
`NUM_*` `-1`, NULL `REMARKS`, and `PROCEDURE_TYPE` 2. The eight columns are
`PROCEDURE_CAT`, `PROCEDURE_SCHEM`, `PROCEDURE_NAME`, `NUM_INPUT_PARAMS`,
`NUM_OUTPUT_PARAMS`, `NUM_RESULT_SETS`, `REMARKS`, `PROCEDURE_TYPE`. Rows are
read with ANSI `SQLGetData` (`SQL_C_CHAR` for the name columns and `REMARKS`,
`SQL_C_SLONG` for the reserved counts and `PROCEDURE_TYPE`); NULL cells report
`SQL_NULL_DATA`.

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLProceduresW` | all three filters null | `SQL_SUCCESS` | — | 8 columns; 2 rows: `(NULL, dbo, usp_customers, -1, -1, -1, NULL, 2)` then `(NULL, dbo, usp_orders, ...)`; row count `-1`; no diagnostic |
| `SQLProcedures` (ANSI) | all three filters null | `SQL_SUCCESS` | — | identical 8 columns and two rows |
| `SQLProceduresW` | `CatalogName` `flex_odbc_test`, `""`, or `fl%`; schema/proc null | `SQL_SUCCESS` | — | 8 columns; no rows; row count 0 (sample catalog is NULL) |
| `SQLProceduresW` | `SchemaName` `dbo` or `d%`; catalog/proc null | `SQL_SUCCESS` | — | 2 rows (pattern matches `dbo`) |
| `SQLProceduresW` | `SchemaName` `""` or `no_such_schema_xyz` | `SQL_SUCCESS` | — | no rows |
| `SQLProceduresW` | `ProcName` `usp_customers` | `SQL_SUCCESS` | — | 1 row (`usp_customers`) |
| `SQLProceduresW` | `ProcName` `usp_%` | `SQL_SUCCESS` | — | 2 rows |
| `SQLProceduresW` | `ProcName` `usp_customer_` | `SQL_SUCCESS` | — | 1 row (`usp_customers`; `_` is one character) |
| `SQLProceduresW` | `ProcName` `no_such_proc_xyz` | `SQL_SUCCESS` | — | no rows; row count 0 |
| `SQLProceduresW` | `ProcName` `usp_customers`, `NameLength3` 13 | `SQL_SUCCESS` | — | 1 row (WCHAR units; a byte reading would read `usp_cu...`) |
| `SQLProceduresW` | `ProcName` `""`, length 0 or `SQL_NTS` | `SQL_SUCCESS` | — | no rows |
| `SQLProceduresW` | `SchemaName` `""`, `CatalogName` `""`, length 0 | `SQL_SUCCESS` | — | no rows |
| `SQLProceduresW` | each non-null name pointer with `-5` | `SQL_ERROR` | `HY090` | nothing installed; no `get_procedures` frame |
| `SQLProceduresW` | all names null with `NameLength1..3` `-5` | `SQL_SUCCESS` | — | 2 rows (null ignores length) |
| `SQLProceduresW` | open cursor, all filters null | `SQL_ERROR` | `24000` | open cursor untouched |
| `SQLProceduresW` | open cursor, `NameLength3` -5 | `SQL_ERROR` | `24000` | gate precedes `HY090` |
| `SQLProceduresW` | after `SQLPrepare`, all filters null | `SQL_SUCCESS` | — | catalog installed; prepared state cleared |
| `SQLExecute` | after the catalog call and `SQLCloseCursor` | `SQL_ERROR` | `HY010` | nothing executed |
| `SQLProceduresW` | `procedures-fail`, state `HYT00` | `SQL_ERROR` | `HYT00` | mapped from the operation reply |
| `SQLProceduresW` | `die-after-connect` | `SQL_ERROR` | `08S01` | sidecar shut down |
| `SQLGetFunctions` | id 67 | `SQL_SUCCESS` | — | `SQL_TRUE` |
| `SQLProceduresW` | null / DBC-as-STMT / freed STMT / post-disconnect | `SQL_INVALID_HANDLE` | — | no diagnostic |

## Test plan

### `sdk/abi-tests/tests/catalog.rs::procedures_w_through_the_dll`

Mirror `procedures_through_the_dll` (line 5396) and
`statistics_w_through_the_dll` (line 10745): the same `CONFIG_ENV_LOCK`,
temporary `driver.properties`, `mock_sidecar_path()`, `library()`, and cleanup.
Add:

- `type ProceduresWFn = unsafe extern "system" fn(SqlHandle, *mut u16, i16,
  *mut u16, i16, *mut u16, i16) -> SqlReturn;` and resolve
  `b"SQLProceduresW\0"`.
- Reuse `wide(text) -> Vec<u16>` (line 974) and `diagnostic_state` (line
  986) with the existing ANSI `GetDiagRecFn`.
- Resolve the existing `AllocHandleFn`, `FreeHandleFn`, `SetEnvAttrFn`,
  `DriverConnectFn`, `DisconnectFn`, `ProceduresFn` (ANSI), `NumResultColsFn`,
  `DescribeColFn`, `FetchFn`, `GetDataFn`, `CloseCursorFn`, `RowCountFn`,
  `ExecDirectFn`, `PrepareFn`, `ExecuteFn`, and `GetFunctionsFn`.
- Set `MOCK_SIDECAR_REPORT` to a file in the temp dir for the frame-count step;
  the mock logs only `request get_procedures` (it never echoes the filter
  values).

Setup: allocate the ENV, set `SQL_ATTR_ODBC_VERSION` to 3, allocate the DBC,
`SQLDriverConnect` with `DSN=mock;` (`SQL_NTS` -3, 128-byte output), allocate
one STMT, and use `wide(...)` buffers for the filters. A helper reads one row
as `[Option<String>; 8]` with ANSI `SQLGetData` (`SQL_C_CHAR` for columns
1–3 and 7, `SQL_C_SLONG` for columns 4–6 and 8); `PROCEDURE_CAT`/`REMARKS`
report `SQL_NULL_DATA`.

1. **All null.** `SQLProceduresW(stmt, null, 0, null, 0, null, 0)` ->
   `SQL_SUCCESS`; `SQLNumResultCols` 8; `SQLDescribeCol` 1–8 reports
   `PROCEDURE_CAT`, `PROCEDURE_SCHEM`, `PROCEDURE_NAME`, `NUM_INPUT_PARAMS`,
   `NUM_OUTPUT_PARAMS`, `NUM_RESULT_SETS`, `REMARKS`, `PROCEDURE_TYPE` (type
   codes `SQL_WVARCHAR`, `SQL_WVARCHAR`, `SQL_WVARCHAR`, `SQL_INTEGER`,
   `SQL_INTEGER`, `SQL_INTEGER`, `SQL_VARCHAR`, `SQL_SMALLINT`);
   `SQLRowCount` `-1`; `SQLFetch` `SQL_SUCCESS` and the helper reads
   `(NULL, dbo, usp_customers, -1, -1, -1, NULL, 2)`; the next `SQLFetch`
   `SQL_SUCCESS` reads `(NULL, dbo, usp_orders, ...)`; the next `SQLFetch` is
   `SQL_NO_DATA`; ANSI `SQLGetDiagRec(stmt, 1, ...)` is `SQL_NO_DATA`
   (diagnostics cleared); `SQLCloseCursor` `SQL_SUCCESS`.
2. **ANSI parity.** ANSI `SQLProcedures(stmt, null, 0, null, 0, null, 0)` ->
   `SQL_SUCCESS`; read the same eight-column count and the same two rows;
   assert equality with step 1, then close.
3. **Catalog forwarded.** With schema/proc null, in turn pass `CatalogName`
   `wide("flex_odbc_test")` `SQL_NTS`, `wide("fl%")` `SQL_NTS`, and
   `wide("")` `NameLength1` 0 -> each `SQL_SUCCESS`, 8 columns, zero rows,
   `SQLFetch` `SQL_NO_DATA`, row count 0; close between calls. Null catalog
   returns the two rows again.
4. **Schema pattern.** With catalog/proc null: `SchemaName` `wide("dbo")` and
   `wide("d%")`, `SQL_NTS` -> `SQL_SUCCESS`, two rows each; `SchemaName`
   `wide("no_such_schema_xyz")` -> zero rows; `SchemaName` `wide("")`,
   `NameLength2` 0 -> zero rows. Close between calls.
5. **Procedure pattern.** With catalog/schema null: `ProcName`
   `wide("usp_customers")` -> one row `usp_customers`; `wide("usp_%")` -> two
   rows; `wide("usp_customer_")` -> one row `usp_customers` (`_` matches one
   character); `wide("no_such_proc_xyz")` -> zero rows; `wide("")` with length
   0 -> zero rows. Close between calls.
6. **WCHAR-unit length.** `ProcName` = `wide("usp_customers")`, `NameLength3`
   **13**, catalog/schema null -> `SQL_SUCCESS`; exactly one row
   `usp_customers`. A byte reading would have consumed six or seven units
   (`usp_cu...`) and returned zero rows. Close.
7. **Empty string vs null.** In turn: `ProcName` `wide("")` with
   `NameLength3` 0 -> `SQL_SUCCESS`, zero rows; `ProcName` `wide("")` with
   `SQL_NTS` -> zero rows; `SchemaName` `wide("")` with `NameLength2` 0 ->
   zero rows; `CatalogName` `wide("")` with `NameLength1` 0 -> zero rows;
   each call closes its cursor. Then all-null filters -> two rows again (null
   is unconstrained); close so the statement is idle.
8. **Negative lengths.** For catalog, schema, and proc in turn, pass `-5`
   with a non-null `wide("x")` (or `wide("usp_customers")` for proc) and the
   other two null -> `SQL_ERROR`, `diagnostic_state` `HY090`. The statement
   stays idle (`SQLNumResultCols` -> `SQL_ERROR`/`HY010`), proving nothing was
   installed. Capture the `request get_procedures` line count before and after
   and assert it did not change.
9. **Null pointer ignores the length.** All three pointers null with
   `NameLength1..3` all `-5` -> `SQL_SUCCESS` and two rows; close.
10. **Cursor state precedes the filters.** ANSI `SQLExecDirect` a two-column
    select (`select customer_id, name from customers`, `SQL_NTS`) ->
    `SQL_SUCCESS` (cursor open, nothing fetched); `SQLProceduresW` with all
    filters null -> `SQL_ERROR`, `diagnostic_state` `24000`; repeat with
    `ProcName` `wide("usp_customers")` and `NameLength3` -5 ->
    `SQL_ERROR`/`24000`; `SQLNumResultCols` still 2 (the cursor is untouched).
    `SQLCloseCursor` -> `SQL_SUCCESS`.
11. **Prepared state cleared.** ANSI `SQLPrepare` the same select (`SQL_NTS`)
    -> `SQL_SUCCESS`; `SQLProceduresW` all-null -> `SQL_SUCCESS`;
    `SQLCloseCursor` -> `SQL_SUCCESS`; `SQLExecute` -> `SQL_ERROR`,
    `diagnostic_state` `HY010`.
12. **Frames.** With `MOCK_SIDECAR_REPORT` set, count lines equal to
    `"request get_procedures"` before and after a successful wide call (+1)
    and after a `-5` proc-length call (+0). The mock does not echo the filter
    arguments; steps 3–7 are what prove the decoded filters reached the
    backend.
13. **Sidecar rejection.** Set `MOCK_SIDECAR_MODE=procedures-fail` and
    `MOCK_SIDECAR_SQLSTATE=HYT00` **before** allocating a second ENV (the mock
    reads its mode at process start), connect a second DBC, allocate a second
    STMT, and call `SQLProceduresW` all-null -> `SQL_ERROR`,
    `diagnostic_state` `HYT00`. Free the second STMT/DBC/ENV and remove the two
    variables.
14. **Transport failure.** Set `MOCK_SIDECAR_MODE=die-after-connect`, allocate
    a third ENV, connect, allocate a STMT, and call -> `SQL_ERROR`,
    `diagnostic_state` `08S01`. Free the handles and remove the variable.
15. **Function id.** ANSI `SQLGetFunctions(dbc, 67, &mut supported)` ->
    `SQL_SUCCESS`, `supported == SQL_TRUE`; the id is shared by both symbols
    and the bitmap is unchanged.
16. **Invalid handles.** `SQLProceduresW(null, ...)` ->
    `SQL_INVALID_HANDLE`; `SQLProceduresW(dbc, ...)` (a DBC token passed as a
    statement handle) -> `SQL_INVALID_HANDLE`; allocate a second STMT,
    `SQLFreeHandle(STMT, ...)` -> `SQL_SUCCESS`, then call ->
    `SQL_INVALID_HANDLE`; finally `SQLDisconnect` the DBC and call on the
    still-live first STMT -> `SQL_INVALID_HANDLE`. No diagnostic is posted;
    these handles are invalid, so `SQLGetDiagRec` cannot be used to read one.

Cleanup: free the live statement only before disconnect (after disconnect the
handle is already invalid), free the DBC and ENV under the lock, and remove
`FLEX_ODBC_CONFIG`, `MOCK_SIDECAR_REPORT`, `MOCK_SIDECAR_MODE`,
`MOCK_SIDECAR_SQLSTATE`.

### Export surface

- `sdk/abi-tests/exported-symbols.txt`: add `"SQLProceduresW"` beside
  `"SQLProcedures"`. `sdk/abi-tests/tests/export_table.rs` compares the actual
  DLL export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` then covers the
  symbol; no separate test body is needed for `procedures_w_export_surface`.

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

- `sdk/abi-tests/tests/catalog.rs::procedures_through_the_dll` (line 5396: the
  eight-column catalog, both sample procedures, the literal catalog versus the
  schema/procedure patterns, the `HY090` negative length, the open-cursor
  `24000` gate, prepared-state clearing, and the invalid handles).
- `test-harness/tests/statement_procedures.rs`: the SDK conformance test of
  record for the ANSI channel.
- Captured replay scenarios (unchanged): `sql_procedures_all`,
  `sql_procedures_catalog`, `sql_procedures_catalog_no_match`,
  `sql_procedures_catalog_percent_literal`, `sql_procedures_schema`,
  `sql_procedures_schema_pattern_percent`, `sql_procedures_schema_no_match`,
  `sql_procedures_proc`, `sql_procedures_proc_pattern_percent`,
  `sql_procedures_proc_pattern_underscore`, `sql_procedures_proc_no_match`,
  `sql_procedures_null_vs_empty`, `sql_procedures_open_cursor`,
  `sql_procedures_after_prepare`, `sql_procedures_then_metadata`,
  `sql_procedures_then_fetch`, `sql_procedures_after_disconnect`, plus the
  `dm` scenarios `sql_procedures_negative_length`,
  `sql_procedures_stale_handle`, and `sql_procedures_null_handle`.

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, `SUPPORTED_CALLS`,
  and `KNOWN_CALLS` are unchanged; the replay runner keeps driving ANSI
  `SQLProcedures` only (its `procedures` mapping stays as it is).
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). The
  `replayable_scenarios_are_the_expected_set` list is unchanged.
- Every existing `sql_procedures_*` scenario keeps its outcome: the seventeen
  flex/portable ones (`all`, `catalog`, `catalog_no_match`,
  `catalog_percent_literal`, `schema`, `schema_pattern_percent`,
  `schema_no_match`, `proc`, `proc_pattern_percent`,
  `proc_pattern_underscore`, `proc_no_match`, `null_vs_empty`, `open_cursor`,
  `after_prepare`, `then_metadata`, `then_fetch`, `after_disconnect`) replay
  green; the three `dm` ones (`negative_length`, `stale_handle`,
  `null_handle`) are never replayed. `SQLProceduresW` does not touch the
  capture or the ANSI result.
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `set_env_attr_invalid_attribute`, `connect_empty_connection_string`, and
  `diag_rec_iteration` are unchanged.
- The Power BI Import fixture does not probe `SQLProceduresW` (there is no
  `knownMissingFunctions` entry and no data-session step), so this change adds
  nothing to that fixture's replay set.
- Assertions: direct `assert_eq!` in the ABI test for the return code, the
  `SQLNumResultCols`/`SQLDescribeCol`/`SQLFetch`/`SQLGetData`/`SQLRowCount`
  result shape, the `SQLGetFunctions` answer, and untouched state;
  `diagnostic_state` for `HY090`, `24000`, `HY010`, `HYT00`, and `08S01`. No
  `step_matches` changes.

Per-scenario replay outcome (no capture scenario is added):

| Scenario | Oracle | Replay / portability |
|---|---|---|
| `procedures_w_all` | ABI 1 | no replay (reference-derived ABI) |
| `procedures_w_matches_ansi` | ABI 2 | no replay |
| `procedures_w_catalog_forwarded` | ABI 3 | no replay |
| `procedures_w_schema_pattern` | ABI 4 | no replay |
| `procedures_w_proc_pattern` | ABI 5 | no replay |
| `procedures_w_length_counts_wchar_units` | ABI 6 | no replay |
| `procedures_w_empty_string_vs_null` | ABI 7 | no replay |
| `procedures_w_negative_name_length` | ABI 8 | no replay |
| `procedures_w_null_pointer_ignores_length` | ABI 9 | no replay |
| `procedures_w_cursor_state_precedes_length` | ABI 10 | no replay |
| `procedures_w_clears_prepared_state` | ABI 11 | no replay |
| `procedures_w_forwards_get_procedures` | ABI 12 | no replay |
| `procedures_w_sidecar_rejection` | ABI 13 | no replay |
| `procedures_w_transport_failure` | ABI 14 | no replay |
| `procedures_w_get_functions_id` | ABI 15 | no replay |
| `procedures_w_invalid_handles` | ABI 16 | no replay (dm reference-only) |
| `procedures_w_export_surface` | `exports_all_entrypoints` | no replay |

## Shared-file updates (coder)

Numbers recomputed from the tree on this branch; do not copy them from the
brief.

- `sdk/abi-tests/exported-symbols.txt`: add `"SQLProceduresW"` after
  `"SQLProcedures"`. `sdk/abi-tests/tests/export_table.rs` compares the actual
  DLL export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` then covers the
  symbol. Add `ProceduresWFn` (beside
  `ProceduresFn`, line 294) and `procedures_w_through_the_dll`.
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/developer/conformance-matrix.md`: title "the 72 exports" -> "the 73 exports"
  (line 1); remove "ANSI only" from the `SQLProcedures` row (line 84) and add a
  `SQLProceduresW` row after it with UTF-16LE filters, `SQLWCHAR`-counted
  `NameLength1..3`, a literal catalog and pattern schema/procedure forwarded
  verbatim, all three names nullable under the `SQL_FALSE` default (`SQL_TRUE`
  identifiers and null `HY009` per the phase-5 attribute spec), a negative
  length other than
  `SQL_NTS` on a non-null pointer as `HY090`, the open-cursor `24000` gate
  before the filter reads, the identical eight-column result set, and the
  inherited `HYT00`/`HY000`/`08S01` mapping; reference-derived, ABI
  `procedures_w_through_the_dll`. Extend the no-capture note (line 126) from
  twenty-four to twenty-five wide entrypoints and name `SQLProceduresW`; add it
  to the `SQLWCHAR`-unit list (line 142).
- `docs/handoff.md`: "72 exports" -> 73 (line 29); add `SQLProceduresW` to the
  surface list (line 33) and to the wide lists (lines 38 and 40–45); change
  "twenty-four Phase 5 wide entrypoints" to twenty-five (line 40). The
  remaining W-list wording (descriptor record forms and the procedure/privilege
  catalog forms, lines 46–48 and 57–61) still denotes `SQLProcedureColumnsW`
  and `SQLTablePrivilegesW`; leave it. The replay counts are unchanged.
- `DEVELOPMENT.md`: "the 72 exports" -> 73 (line 207); the ABI test row `49`
  -> `50` (line 176); the `ffi/statement.rs` description that names "the ANSI
  `SQLProcedures`" (line 93) -> "`SQLProcedures` (with its wide
  `SQLProceduresW`)".
- `docs/archive/roadmap.md`: Phase 5 ledger line (line 731) — add `SQLProceduresW` to
  the landed wide list. The remaining W-list still names the descriptor record
  forms and the procedure/privilege catalog forms (`SQLProcedureColumnsW`,
  `SQLTablePrivilegesW`).
- `sdk/src/odbc/ffi/mod.rs`: add `SQLProceduresW` to the `statement` re-export
  list (line 41).
- `sdk/src/odbc/functions.rs`: **no change.** `SQL_API_SQLPROCEDURES` (67)
  covers both symbols and is already `true` (line 133).
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 50)`. Update the comment (lines 146–150) to "73
  exported symbols over 48 supported ids (the twenty-five W symbols share ids
  6, 7, 8, 11, 17, 19, 21, 40, 41, 45, 47, 53, 54, 60, 62, 65, 67, 1007, 1008,
  1010, 1011, 1014, 1016, 1017, and 1020)".
- `sdk/src/odbc/ffi/statement.rs`: add `SQLProceduresW` beside the ANSI
  entrypoint under `guard_with_handle` + the same handle/connection/cursor/
  filter order. Prefer factoring the shared flow out of `procedures` the way
  `tables(...)`/`columns(...)` serve both forms, with a `wide` flag selecting
  `read_wide_filter`. There is no required-name check: all three reads are
  null-tolerant. Reuse `handles::ProceduresFilters`, the existing
  `get_procedures` request (field 31), `begin_catalog_call`, and
  `install_catalog_result`. No protocol change.
- The mock and the CSV samples: **no change.** They already answer
  `get_procedures` and expose the sample procedure catalog; the width is a
  host-boundary concern only.
- `.claude/rules/odbc-behavior.md` and `.claude/rules/wire-protocol.md`:
  **architect-owned.** The `SQLProcedures` bullet and the wide count/list are
  stale after this slice; when permitted, add `SQLProceduresW` (UTF-16LE
  filters, `SQLWCHAR`-counted `NameLength1..3`, literal catalog and pattern
  schema/procedure, all names nullable, negative other than `SQL_NTS` `HY090`,
  open-cursor gate first, the eight-column result set) and the wide
  count/list; `get_procedures` belongs in the wire-protocol envelope list.

## Conflicts / pending

- **No SQL Server capture exists** for `SQLProceduresW`; the ANSI
  `sql_procedures_*` captures and the direct-FFI ABI test are the only oracle.
  The SQL Server ANSI driver exports no W entrypoint and CI has no SQL Server,
  so no capture is possible for the wide form; the capture-based replay set is
  unchanged.
- **The function page is silent on the null-pointer rule for all three
  names.** The Arguments section states only the empty-string, pattern, and
  metadata-id rules; the landed ANSI host (`read_filter`) defines a null
  pointer as the unconstrained filter. The wide form mirrors ANSI; this is a
  documented reference gap, not a capture conflict.
- **`HY009` is not staged in this wide fixture.** The reference's `HY009` rows
  require effective `SQL_ATTR_METADATA_ID = SQL_TRUE`; the fixture leaves the
  implemented attribute at its `SQL_FALSE` default, so all three names may be
  null here. The `SQL_TRUE` paths are reference-derived phase-5 scenarios.
- **`HY090` is DM-produced but the host produces it in the direct-FFI test.**
  The reference marks "(DM)"; the direct-FFI wide test calls the DLL, so the
  host returns the same `SQL_ERROR`/`HY090` (the same producer difference the
  ANSI captures already document). This is not a behavior conflict.
- **The catalog's literal-versus-pattern distinction cannot be positively
  staged.** The mock models the sample catalog as NULL, so every non-null
  `CatalogName` (literal or `%`) yields zero rows. The schema/procedure pattern
  steps prove the pattern path; the literal catalog is reference-derived.
- **Schema matching is backend-owned.** The mock uses the same `like` matcher
  for schema and procedure names, so `dbo` and `d%` match the sample schema;
  the reference's "`""` denotes procedures without a schema" is not positively
  staged (the sample procedures have a schema), matching the
  `SQLPrimaryKeysW`/`SQLStatisticsW` precedent.
- **The mock cannot echo catalog filter arguments.** `MOCK_SIDECAR_REPORT`
  logs only `request get_procedures`, so no ABI step asserts the forwarded
  string bytes. The pattern, empty/null, catalog, and unit-count steps prove
  the decoded filters reached the backend through their result sets.
- **Non-ASCII filters cannot be positively staged.** The sample procedures are
  ASCII, so a non-ASCII filter yields an empty result and cannot prove exact
  code-point round-tripping. The ABI test asserts ASCII text and unit counts;
  the UTF-16 decode itself is covered by
  `strings.rs::wide_non_ascii_round_trips`.
- **A malformed but successful catalog reply is still `HY000`-deferred**
  (`docs/archive/deferred.md`, 2026-12-03, open). There is no mock mode for it; the
  wide form inherits the ANSI gap and is not tested for it here.
- **The `HY090` "maximum length exceeded" row is unreachable** through
  `SQLSMALLINT` lengths (resolved decision 2) and is not tested.
- **Captured rows are not portable.** SQL Server returns its own catalog,
  schemas (`dbo`/`sys`), `name;group` procedure identifiers, and
  `PROCEDURE_TYPE` 2. The ABI test pins only the mock's sample catalog rows; no
  capture value is matched.
