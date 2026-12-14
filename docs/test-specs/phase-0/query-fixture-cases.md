# Query fixture edge-case matrix (Phase 0)

This spec covers task `0-query-fixture-cases`: the checked-in query baseline flips
to `schemaVersion: 2` with typed column metadata and NULL cells, and the fixture
grows a five-case edge matrix on top of the three recaptured cases. The capture
tool (`tools/sqlserver-baseline/`) learns to emit v2 and the mock mirror and the
harness tests are updated by the coder and tester around it.

This slice adds **no driver or wire change** and **no function-baseline
scenario**. It does change sample metadata and selection: the C# and Java
`QueryCatalog` entries (and the Rust starter's `customer_types_schema()`) are
corrected for the three legacy cases so their `SQLDescribeCol` output matches
the v2 capture, and the C#/Java conformance waves select those three legacy
cases until the C#/Java epics cover the full matrix. The v2 loader, NULL-aware
comparator, `readAs`, parameter binding, and result-metadata assertions already
landed in `0-query-fixture-schema` (PR #540); this slice supplies the captured
fixture the runner consumes.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17

## Reference digest

Verbatim from the page above, fetched once on 2026-12-13 for
`0-query-fixture-schema` and reused here (not refetched). Do not paraphrase. Only
the rows this fixture exercises are copied; the page's remaining SQLSTATE rows
cover conversion and async paths this tier does not assert.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA, SQL\_STILL\_EXECUTING,
SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLSTATE

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01004 | String data, right truncated | Not all of the data for the specified column, *Col\_or\_Param\_Num*, could be retrieved in a single call to the function. SQL\_NO\_TOTAL or the length of the data remaining in the specified column prior to the current call to **SQLGetData** is returned in \**StrLen\_or\_IndPtr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) For more information on using multiple calls to **SQLGetData** for a single column, see "Comments." |
| 07006 | Restricted data type attribute violation | The data value of a column in the result set cannot be converted to the C data type specified by the argument *TargetType*. |
| 07009 | Invalid descriptor index | The value specified for the argument *Col\_or\_Param\_Num* was 0, and the SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_OFF. The value specified for the argument *Col\_or\_Param\_Num* was greater than the number of columns in the result set. The *Col\_or\_Param\_Num* value was not equal to the ordinal of the parameter that is available. (DM) The specified column was bound. This description does not apply to drivers that return the SQL\_GD\_BOUND bitmask for the SQL\_GETDATA\_EXTENSIONS option in **SQLGetInfo**. (DM) The number of the specified column was less than or equal to the number of the highest bound column. This description does not apply to drivers that return the SQL\_GD\_ANY\_COLUMN bitmask for the SQL\_GETDATA\_EXTENSIONS option in **SQLGetInfo**. (DM) The application has already called **SQLGetData** for the current row; the number of the column specified in the current call was less than the number of the column specified in the preceding call; and the driver does not return the SQL\_GD\_ANY\_ORDER bitmask for the SQL\_GETDATA\_EXTENSIONS option in **SQLGetInfo**. (DM) The *TargetType* argument was SQL\_ARD\_TYPE, and the *Col\_or\_Param\_Num* descriptor record in the ARD failed the consistency check. (DM) The *TargetType* argument was SQL\_ARD\_TYPE, and the value in the SQL\_DESC\_COUNT field of the ARD was less than the *Col\_or\_Param\_Num* argument. |
| 22002 | Indicator variable required but not supplied | *StrLen\_or\_IndPtr* was a null pointer and NULL data was retrieved. |
| 24000 | Invalid cursor state | (DM) The function was called without first calling **SQLFetch** or **SQLFetchScroll** to position the cursor on the row of data required. (DM) The *StatementHandle* was in an executed state, but no result set was associated with the *StatementHandle*. A cursor was open on the *StatementHandle* and **SQLFetch** or **SQLFetchScroll** had been called, but the cursor was positioned before the start of the result set or after the end of the result set. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. The value specified for argument *BufferLength* was less than 4, the *Col\_or\_Param\_Num* argument was set to 0, and the driver was an ODBC 2\*.x\* driver. |
| HYC00 | Optional feature not implemented | The driver or data source does not support use of **SQLGetData** with multiple rows in **SQLFetchScroll**. This description does not apply to drivers that return the SQL\_GD\_BLOCK bitmask for the SQL\_GETDATA\_EXTENSIONS option in **SQLGetInfo**. The driver or data source does not support the conversion specified by the combination of the *TargetType* argument and the SQL data type of the corresponding column. This error applies only when the SQL data type of the column was mapped to a driver-specific SQL data type. The driver supports only ODBC 2\*.x\*, and the argument *TargetType* was one of the following: SQL\_C\_NUMERIC SQL\_C\_SBIGINT SQL\_C\_UBIGINT and any of the interval C data types listed in [C Data Types](../appendixes/c-data-types) in Appendix D: Data Types. The driver only supports ODBC versions prior to 3.50, and the argument *TargetType* was SQL\_C\_GUID. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |

### Argument rules

*Col\_or\_Param\_Num* [Input] For retrieving column data, it is the number of
the column for which to return data. Result set columns are numbered in
increasing column order starting at 1. The bookmark column is column number 0;
this can be specified only if bookmarks are enabled.

*TargetValuePtr* [Output] Pointer to the buffer in which to return the data.

*TargetValuePtr* cannot be NULL.

*BufferLength* [Input] Length of the \**TargetValuePtr* buffer in bytes.

The driver uses *BufferLength* to avoid writing past the end of the
\**TargetValuePtr* buffer when returning variable-length data, such as
character or binary data. Note that the driver counts the null-termination
character when returning character data to \**TargetValuePtr*. \**TargetValuePtr*
must therefore contain space for the null-termination character, or the driver
will truncate the data.

**SQLGetData** returns SQLSTATE HY090 (Invalid string or buffer length) when
*BufferLength* is less than 0 but not when *BufferLength* is 0.

*StrLen\_or\_IndPtr* [Output] Pointer to the buffer in which to return the
length or indicator value. If this is a null pointer, no length or indicator
value is returned. This returns an error when the data being fetched is NULL.

**SQLGetData** can return the following values in the length/indicator buffer:

- The length of the data available to return
- SQL\_NO\_TOTAL
- SQL\_NULL\_DATA

### SQL_NULL_DATA and part reads

Step 2 of "Retrieving Data with SQLGetData", verbatim:

> 2. Sets \**StrLen\_or\_IndPtr* to SQL\_NULL\_DATA if the data is NULL. If the data is NULL and *StrLen\_or\_IndPtr* was a null pointer, **SQLGetData** returns SQLSTATE 22002 (Indicator variable required but not supplied).

Step 7's character/binary length bullet, verbatim:

> - For character or binary data, this is the length of the data after conversion and before truncation due to *BufferLength*. If the driver cannot determine the length of the data after conversion, as is sometimes the case with long data, it returns SQL\_SUCCESS\_WITH\_INFO and sets the length to SQL\_NO\_TOTAL. (The last call to **SQLGetData** must always return the length of the data, not zero or SQL\_NO\_TOTAL.) If data was truncated due to the SQL\_ATTR\_MAX\_LENGTH statement attribute, the value of this attribute - as opposed to the actual length - is placed in \**StrLen\_or\_IndPtr*. This is because this attribute is designed to truncate data on the server before conversion, so the driver has no way of figuring out what the actual length is. When **SQLGetData** is called multiple times in succession for the same column, this is the length of the data available at the start of the current call; that is, the length decreases with each subsequent call.

"Retrieving Variable-Length Data in Parts", verbatim:

> **SQLGetData** can be used to retrieve data from a column that contains variable-length data in parts - that is, when the identifier of the SQL data type of the column is SQL\_CHAR, SQL\_VARCHAR, SQL\_LONGVARCHAR, SQL\_WCHAR, SQL\_WVARCHAR, SQL\_WLONGVARCHAR, SQL\_BINARY, SQL\_VARBINARY, SQL\_LONGVARBINARY, or a driver-specific identifier for a variable-length type.
>
> To retrieve data from a column in parts, the application calls **SQLGetData** multiple times in succession for the same column. On each call, **SQLGetData** returns the next part of the data. It is up to the application to reassemble the parts, taking care to remove the null-termination character from intermediate parts of character data. If there is more data to return or not enough buffer was allocated for the terminating character, **SQLGetData** returns SQL\_SUCCESS\_WITH\_INFO and SQLSTATE 01004 (Data truncated). When it returns the last part of the data, **SQLGetData** returns SQL\_SUCCESS. Neither SQL\_NO\_TOTAL nor zero can be returned on the last valid call to retrieve data from a column, because the application would then have no way of knowing how much of the data in the application buffer is valid. If **SQLGetData** is called after this, it returns SQL\_NO\_DATA.

> **SQLGetData** cannot be used to return fixed-length data in parts. If **SQLGetData** is called more than one time in a row for a column containing fixed-length data, it returns SQL\_NO\_DATA for all calls after the first.

The reference leaves the SQL Server `SQLDescribeCol` type code, column size,
decimal digits, and nullability to the driver, so the capture is the oracle for
those four fields. The 256-byte part size and the `SQL_C_CHAR`/`SQL_C_WCHAR`
choice are the harness's, not the reference's.

## Scenarios

The checked-in document is `schemaVersion: 2`. Every case carries the five
`SQLDescribeCol` column fields and `ordered: true`; a JSON `null` cell is
`SQL_NULL_DATA`. The capture tool writes `capturedWith.tool =
sqlserver-baseline/2`.

`execAs` selects the execute entrypoint. `char` (the default) sends the SQL
through the ANSI `SQLExecDirect` in the active code page, so its text must be
ASCII; a non-ASCII `char` case is a load error and must use `execAs: wchar`.
`wchar` sends the SQL as UTF-16LE through `SQLExecDirectW`.

- `country_revenue` — recaptured v2: two typed columns (varchar country, decimal
  aggregate revenue) and four ordered rows; the metadata is now asserted.
- `customer_types` — recaptured v2: seven typed columns (integer, nvarchar,
  varchar, timestamp, decimal, bit, float) and six ordered rows.
- `order_types` — recaptured v2: seven typed columns and seven ordered rows.
- `scalar_edge_values` — one literal SELECT covering NULL, min, max, zero, and
  empty in one shape across integer, text, decimal, double, bit, and timestamp.
  The SQL uses the H2/SQL Server common subset; see
  `query-fixture-portable-sql.md`.
- `wide_text` — a char-read case (`# execAs: wchar`, `readAs` default char) with
  a 300-byte literal (forces the 256-byte part-read `01004` path) and an
  `N'café'` accented value.
- `unicode_wchar` — tagged `# readAs: wchar` and `# execAs: wchar`: `N'café'`
  and the surrogate-pair emoji `N'😀'` read as `SQL_C_WCHAR`.
- `many_rows` — a deterministic three-way cross join of 3 customers × 7 orders ×
  7 orders (147 ordered rows), so the host paginates past `PAGE_SIZE = 100`.
- `empty_result` — a real three-column schema with zero rows
  (`... where 1 = 0`).

## Expected outcomes

| Case | Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- | --- |
| `all` | `SQLExecDirect` | `SQL_SUCCESS` | n/a | fixture SQL, `SQL_NTS`; `wchar` cases use `SQLExecDirectW` |
| all | `SQLNumResultCols` | `SQL_SUCCESS` | n/a | count equals `columns.len()` |
| all | `SQLDescribeCol` | `SQL_SUCCESS` | n/a | name/typeCode/columnSize/decimalDigits/nullable equal the fixture |
| `scalar_edge_values`, `empty_result` | `SQLFetch` then `SQLGetData` | `SQL_SUCCESS` | n/a | NULL cell → indicator `SQL_NULL_DATA`; empty text is `""` |
| `wide_text` | `SQLGetData(SQL_C_CHAR)` | `SQL_SUCCESS_WITH_INFO` then `SQL_SUCCESS` | 01004 on the non-final part | assembled text is 300 bytes; accented text matches |
| `unicode_wchar` | `SQLGetData(SQL_C_WCHAR)` | `SQL_SUCCESS` | n/a | UTF-16LE accented and emoji text match |
| `many_rows` | `SQLFetch` / page fetch | `SQL_SUCCESS` then `SQL_NO_DATA` | n/a | 147 ordered rows across two pages |
| `empty_result` | `SQLFetch` | `SQL_NO_DATA` | n/a | zero rows after three described columns |
| all | `compare_query_rows` | `Ok` | n/a | NULL-aware, numeric/boolean normalized |

## Replay plan

- `DriverApi` methods needed: existing `bind_parameter_value`, `exec_direct`,
  `num_result_cols`, `describe_col`, `fetch`, `get_data`, `get_data_bytes`,
  `get_diag_rec`. No new harness method.
- Replay test location and scenario filter:
  `test-harness/tests/query_baseline_replay.rs::golden_queries_against_the_mock`
  asserts the eight-case set and runs every case through the mock. The
  cross-implementation gate is `cargo run -p flex-odbc-test-harness --
  --library --queries --sidecar <mock>`, which drives
  `query_baseline_replay::run_query_cases`.
- Case classification: these are query fixtures, not `ScenarioDefinition`s, so
  there are no `replay`/`portability` values. All eight cases are **golden**:
  the mock must mirror `GOLDEN_CASES` for every one, including metadata, NULL
  cells, `readAs: wchar`, `execAs: wchar`, and the 147-row pagination.
  `golden_queries_against_the_mock` stays RED until that mirror lands — that is
  the expected test-first state. The portable-SQL rewrite is
  `query-fixture-portable-sql.md`.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- No function `ScenarioDefinition` is added and `REQUIRED_SCENARIOS` does not
  change.
- Sample implementation obligations (coder): the C# and Java `QueryCatalog`
  entries and the Rust starter's `customer_types_schema()` currently report
  legacy metadata that now contradicts the v2 capture and fails the new
  `SQLDescribeCol` assertions. Correct all three: `customer_types.rating` 8
  (`SQL_DOUBLE`) → 6 (`SQL_FLOAT`); `order_types.discount_rate` 8 → 6; and
  `country_revenue`'s `SUM(revenue)` type 3 / columnSize 10 / nullable false →
  type 3 / 38 / nullable true. The in-process CSV server uses the Rust schema,
  so the CI Rust job (`--case customer_types`) is affected too.
- Sample case selection (coder): the C# and Java sample waves are not extended
  to the new matrix (ADR 0015, and the Java job keeps its current pass bar).
  Their CI jobs and `scripts/test.ps1` must select the three legacy cases
  (`country_revenue`, `customer_types`, `order_types`) explicitly. The mock tier
  and the host tier with the mock remain the full-matrix acceptance.
- Mock `max_rows` (coder): for `many_rows` the mock must bound the first
  execute page at the requested `max_rows` (100 of 147 rows, `has_more`), so
  the host actually paginates across two pages instead of receiving all 147 at
  once.
- `--dm` tier: it consumes the checked-in v2 document and now iterates the
  matrix, so it must skip or handle every case whose expected rows contain a
  NULL cell (`scalar_edge_values` today) rather than error. It is not the
  acceptance gate.
- The fixture commit is otherwise frozen: the v2 document, the case matrix, and
  the CSV views are not reopened for these implementation changes.
- The reduced Rust starter implements only `customer_types` (ADR 0015 decision
  6), so `--library --queries` without a sidecar cannot pass this matrix. The
  mock tier and `--library --queries --sidecar <mock>` are the acceptance gate.
- Assertions: `query_fixture_schema.rs` checks the checked-in v2 document shape
  and case matrix; the mock tier checks the runner's execute → metadata →
  fetch → get-data path with `compare_query_rows`.

## Conflicts / pending

- No reference/capture conflict. The four metadata fields are driver-defined and
  captured; the SQL Server `SQLDescribeCol` values (for example `SQL_FLOAT` 6
  for a `FLOAT` column and the widened `SUM(decimal)` column size) are the
  oracle the mock must mirror.
- The v2 `parameters` array path has no captured query fixture: no checked-in
  query case carries `parameters`, so only the inline `query_fixture_schema`
  tests exercise it. Recorded in `docs/deferred.md`.
