# Java sample Power BI replay gaps (Phase 0, task `java-power-bi-gaps`)

After `java-h2-arbitrary-sql` (#614) and `java-catalog-identity` (#618), the
Java H2 sample still has three gaps when it replays the checked-in Power BI
fixtures. Two are sample-owned and one is a fixture defect:

1. **Row-value decimal scale.** `H2Backend.toCell` emits
   `DecimalValue(unscaled, BigDecimal.scale())`, while the wire contract
   (`docs/developer/sidecar-guide.md` §7) requires a decimal cell's `scale` to equal the
   column's `decimal_digits`, in `0..=38`. H2's `SUM` over a double-precision
   expression returns a `DECIMAL` whose value can have a negative scale
   (`10` as `1E+1`) while the descriptor's `decimal_digits` is `0`, so the host
   rejects the cell with `HY000`.
2. **SQL_ALL_CATALOGS enumeration.** The reference defines
   `SQLTables(SQL_ALL_CATALOGS, "", "", ...)` as the catalog list, where every
   column except `TABLE_CAT` is NULL. The Java `TableCatalog` treats the empty
   schema as a literal empty schema and returns no rows.
3. **Fixture defect.** DirectQuery step `349-fetch` asserts the trailing
   `SQL_NO_DATA` of a parameterized statement whose bound values the trace does
   not record. The fixture synthesizes those values, so the row count is not
   reproducible by a real executor; the phase-4 spec already says the model
   reproduces the captured row counts, not a re-evaluation of the SQL.

This fixture changes the Java sample's tests and one simulator fixture. It is
sample- and fixture-only: no ODBC entrypoint, SQLSTATE surface, wire message,
host, proto, or SQL Server baseline changes. `test-data/expected/*` is
untouched. The normative source for the catalog behavior is the `SQLTables`
reference page below; the decimal rule is the project wire contract, not a
reference capture.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqltables-function?view=sql-server-ver17
- `docs/developer/sidecar-guide.md` §7 (the decimal `scale`/`decimal_digits` wire rule)
- `docs/test-specs/phase-4/power-bi-directquery-trace.md` (the DirectQuery
  fixture, its query model, and the synthesized-parameter deviation)
- `docs/test-specs/phase-0/java-catalog-identity.md` (the catalog identity and
  filter semantics this fixture extends)

## Reference digest

Verbatim from the `SQLTables` page above (fetched once for this task,
2026-12-14). Do not paraphrase.

### Returns

```text
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.
```

### SQLSTATE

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

### Argument rules

*StatementHandle* [Input] Statement handle for retrieved results.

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

*TableType* [Input] List of table types to match. Notice that the
SQL_ATTR_METADATA_ID statement attribute has no effect upon the *TableType*
argument. *TableType* is a value list argument, regardless of the setting of
SQL_ATTR_METADATA_ID.

### Comments (applicable rules, verbatim)

The *SchemaName* and *TableName* arguments accept search patterns. The
*CatalogName* argument accepts search patterns if the SQL_ODBC_VERSION
environment attribute is SQL_OV_ODBC3; it does not accept search patterns if
SQL_OV_ODBC2 is set. If SQL_OV_ODBC3 is set, an ODBC 3*.x* driver will require
that wildcard characters in the *CatalogName* argument be escaped to be treated
literally.

To support enumeration of catalogs, schemas, and table types, the following
special semantics are defined for the *CatalogName*, *SchemaName*, *TableName*,
and *TableType* arguments of **SQLTables**:

- If *CatalogName* is SQL_ALL_CATALOGS and *SchemaName* and *TableName* are
  empty strings, the result set contains a list of valid catalogs for the data
  source. (All columns except the TABLE_CAT column contain NULLs.)

If *TableType* is not an empty string, it must contain a list of comma-separated
values for the types of interest; each value can be enclosed in single quotation
marks (') or unquoted, for example, 'TABLE', 'VIEW' or TABLE, VIEW. An
application should always specify the table type in uppercase; the driver should
convert the table type to whatever case is needed by the data source. If the
data source does not support a specified table type, **SQLTables** does not
return any results for that type.

**SQLTables** returns the results as a standard result set, ordered by
TABLE_TYPE, TABLE_CAT, TABLE_SCHEM, and TABLE_NAME.

### Result columns (verbatim)

| Column name | Column number | Data type | Comments |
| --- | --- | --- | --- |
| TABLE_CAT (ODBC 1.0) | 1 | Varchar | Catalog name; NULL if not applicable to the data source. If a driver supports catalogs for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have catalogs. |
| TABLE_SCHEM (ODBC 1.0) | 2 | Varchar | Schema name; NULL if not applicable to the data source. If a driver supports schemas for some tables but not for others, such as when the driver retrieves data from different DBMSs, it returns an empty string ("") for those tables that do not have schemas. |
| TABLE_NAME (ODBC 1.0) | 3 | Varchar | Table name. |
| TABLE_TYPE (ODBC 1.0) | 4 | Varchar | Table type name; one of the following: "TABLE", "VIEW", "SYSTEM TABLE", "GLOBAL TEMPORARY", "LOCAL TEMPORARY", "ALIAS", "SYNONYM", or a data source-specific type name. The meanings of "ALIAS" and "SYNONYM" are driver-specific. |
| REMARKS (ODBC 1.0) | 5 | Varchar | A description of the table. |

## Scope

The changes are the Java sample's decimal cell mapping and `TableCatalog`, plus
one simulator fixture curation. The wire layer, the host, `SQLColumns`/
`SQLPrimaryKeys`/`SQLForeignKeys`, the other catalog functions, and every
existing JUnit test are unchanged. The sample still makes no DirectQuery
capability claim.

- **Decimal cells.** When the arbitrary-SQL (catalog-miss) path derives a
  result schema, a `DECIMAL`/`NUMERIC` column's wire `decimal_digits` is the
  larger of (a) the clamped JDBC metadata scale (`0..=38`) and (b) the largest
  scale any non-NULL value in that column actually carries across the whole
  result, capped at 38. Because `fetch` replies carry only pages (the result
  and columns are sent once with execute), the final digits must be known
  before the first page is emitted: the backend materializes the arbitrary
  result rows when the derived schema contains a decimal column, computes the
  final digits, then exact-rescales every decimal cell to those digits (no
  rounding) and serves pages from memory. Arbitrary results with no decimal
  column keep the existing streaming path; recognized catalog queries, escapes,
  and catalog functions keep their authored digits. The column is not
  re-typed: it stays a DECIMAL as H2 reports it, and the host's
  `SQLGetData(SQL_C_DOUBLE)` conversion then succeeds. Every non-NULL decimal
  cell's wire `scale` equals its column's `decimal_digits`, in `0..=38`
  (`docs/developer/sidecar-guide.md` §7); the value stays exact and is never rounded. The
  only remaining non-representable case is a value whose own scale exceeds 38
  (the wire maximum), which stays a sample-error `HY000`.
- **SQL_ALL_CATALOGS.** `TableCatalog.rows("%", "", "", <TableType>)` returns
  exactly one row: `(flex_odbc_test, NULL, NULL, NULL, NULL)`. The reference's
  condition is the catalog `SQL_ALL_CATALOGS` (`"%"`) plus an empty-string
  schema and table; `TableType` is not part of it, so `""`, `"TABLE"`, and a
  null table type all enumerate. Every other filter combination keeps the
  pattern/value-list/literal semantics pinned by `CatalogIdentityTest`. In
  particular `("%", null, null, null)` still returns the two sample tables, and
  a non-empty schema or table, or a catalog other than exactly `"%"`, does not
  enumerate.
- **Fixture curation.** DirectQuery step `349-fetch` keeps its place and its
  `SQLFetch` call but loses its `expect` block, so it executes unasserted.
  Every other fixture expectation is untouched.

## The three changes

The implementation is the coder's; this fixture pins the behavior only.

1. **Decimals.** `H2Backend.deriveSchema` clamps a decimal column's JDBC
   metadata scale to `0..=38`, then, when the arbitrary result contains a
   decimal column, widens the column's `decimal_digits` to the largest scale
   any non-NULL value in that column carries across the whole result (capped at
   38). Because pages are served after the schema is sent once with execute,
   the backend materializes the arbitrary rows before it derives the final
   digits, exact-rescales every decimal cell to them
   (`BigDecimal.setScale(digits)` without a rounding mode, or an exact
   equivalent) so `1E+1` becomes `(10, 0)` and `850.25` becomes `(85025, 2)`,
   and then serves pages from memory. Arbitrary results with no decimal column
   keep the existing streaming path; catalog queries, escapes, and catalog
   functions keep their authored digits. No other value family changes. A value
   whose own scale exceeds 38 remains a sample-error `HY000`.
2. **Catalog.** `TableCatalog.rows` recognizes the enumeration when the catalog
   is exactly `"%"`, the schema is `""`, and the table is `""`, regardless of
   `TableType`, and returns the one catalog row; the five-cell descriptor is
   unchanged and cells 1-4 are `DataCell.NULL`. Ordinary filters are
   unchanged.
3. **Fixture.** `test-data/power-bi/direct-query/power-bi-directquery.json`
   step `349-fetch` loses its `expect` block (the step stays). Update
   `tools/client-simulator/tests/replay_direct.rs` to the new counts, and the
   phase-4 spec and `docs/archive/deferred.md` prose. The reason is recorded under
   **Deviations** in the phase-4 spec: a parameterized statement's trailing
   fetch return is unasserted when it depends on bound values the trace does
   not record; the step still executes.

## Tests

One line per scenario. All are in-process JUnit 5 tests; none is a captured
`ScenarioDefinition`.

| # | Scenario | File | What it proves |
|---|---|---|---|
| 1 | `allCatalogsReturnsTheSingleCatalogRow` (new) | `model/CatalogIdentityTest` | `SQL_ALL_CATALOGS` enumerates for the empty, `TABLE`, and null table types and returns exactly one row `(flex_odbc_test, NULL, NULL, NULL, NULL)` |
| 2 | `catalogEnumerationNeedsTheEmptySchemaAndTableNames` (new) | `model/CatalogIdentityTest` | `("%", null, null, null)` and `("%", "dbo", null, "")` keep the two tables; a non-empty table, a non-`%` catalog, and the empty catalog stay empty |
| 3 | `decimalCellsCarryTheColumnDecimalDigits` (new) | `backend/H2WireBackendTest` | every decimal cell on the wire has its column's `decimal_digits`; the captured aggregate's C2 (`DECIMAL`, digits 0) carries exact `5/10/2/6` with no `HY000` path |
| 4 | `fractionalDecimalAggregateWidensTheColumnScale` (new) | `backend/H2WireBackendTest` | a `DECIMAL` aggregate of a `DECIMAL(10,2)` column whose value carries scale 2 widens `decimal_digits` to 2 and emits unscaled `85025` at scale 2 instead of `HY000` |

Kept green: every existing test in `CatalogIdentityTest` and
`H2WireBackendTest` (115 before this fixture), and the full JUnit suite
(`H2BackendTest`'s URL/independence invariants, `H2QueryPathTest`,
`H2ProceduresEscapesTest`, `H2QueryFixtureCoverageTest`,
`CatalogSeamParityTest`, `WireBackendParityTest`, the controller/server tests).

### Wire-test SQL

The JUnit test enters at the sidecar boundary, which is what the Java backend
receives: the host normalizer rewrites the captured
`sum({ fn convert("quantity", SQL_FLOAT) })` to
`sum(CAST("quantity" AS DOUBLE PRECISION))` before it crosses the wire. H2 then
reports that aggregate as a `DECIMAL` column with `decimal_digits` 0 and a value
with a negative scale, so the test uses the normalized text. A raw
`{ fn convert(..., SQL_FLOAT) }` in the JUnit test would fail in H2's JDBC
escape processor (`HY004 Unknown data type: "SQL_FLOAT"`) and would not
exercise the sample defect. See **Host-normalizer diagnosis**.

The fractional-aggregate scenario enters with the normalized
`select sum(cast("revenue" as double precision)) as "C1" from
"flex_odbc_test"."dbo"."orders"` (the host form of Power BI's
`sum({ fn convert("revenue", SQL_FLOAT) })`). H2 reports that `SUM` column as
`DECIMAL` with `decimal_digits` 0 and the value `850.25` at scale 2; the same
raw `{ fn convert(..., SQL_FLOAT) }` would fail H2's JDBC escape processor with
`HY004` and would not exercise the defect.

## Expected outcomes

| # | Expected |
|---|---|
| 1 | one row for table type `""`, `"TABLE"`, and null; cell 0 is `flex_odbc_test`, cells 1-4 are NULL |
| 2 | `("%", null, null, null)` and `("%", "dbo", null, "")` return 2; `("%", "", "customers", "")`, `("", "", "", "")`, and `("flex%", "", "", "")` return 0 |
| 3 | 4 rows; column C2 is `DECIMAL` with `decimal_digits` 0; C2 unscaled values are `5, 10, 2, 6` at scale 0; column C1 is `DECIMAL` with `decimal_digits` 2; every decimal cell's scale equals its column's digits and every decimal column's digits is `>= 0` |
| 4 | 1 row; column C1 is `DECIMAL` with `decimal_digits` 2; the value is unscaled `85025` at scale 2 (850.25); every decimal cell's scale equals its column's digits and every decimal column's digits is in `0..38` |

## Test pin (normative)

Each round is **test-first**. With a round's scenarios in place and before its
implementation, `test-compile` passes and the focused run is red only on that
round's new red scenarios.

Measured on this branch on 2026-12-14:

```text
mvn -B -q -f samples\java-sample\pom.xml test-compile
  PASS

mvn -B -q -f samples\java-sample\pom.xml test "-Dtest=CatalogIdentityTest,H2WireBackendTest"
  H2WireBackendTest:   Tests run: 96,  Failures: 1, Errors: 0
  CatalogIdentityTest: Tests run: 22,  Failures: 1, Errors: 0
  Total:               Tests run: 118, Failures: 2, Errors: 0
```

Red scenarios and their first error line:

```text
H2WireBackendTest.decimalCellsCarryTheColumnDecimalDigits
  C2 wire decimal scale ==> expected: <0> but was: <-1>
CatalogIdentityTest.allCatalogsReturnsTheSingleCatalogRow
  tableType [] ==> expected: <1> but was: <0>
```

`CatalogIdentityTest.catalogEnumerationNeedsTheEmptySchemaAndTableNames` is
green before and after; it pins unchanged ordinary-filter behavior. With the
implementation in place, the focused suite (118 tests) and the full JUnit
suite are green.

Correction measured on this branch on 2026-12-15 (task
`java-decimal-aggregate-scale`, scenario 4):

```text
mvn -B -q -f samples\java-sample\pom.xml test-compile
  PASS

mvn -B -q -f samples\java-sample\pom.xml test "-Dtest=H2WireBackendTest"
  Tests run: 98, Failures: 1, Errors: 0
```

The single red scenario and its first error line:

```text
H2WireBackendTest.fractionalDecimalAggregateWidensTheColumnScale
  HY000 decimal value 850.25 does not fit scale 0 ==> expected: <true> but was: <false>
```

`H2WireBackendTest.decimalCellsCarryTheColumnDecimalDigits` stays green with
the integral aggregate's pinned `decimal_digits` 0 and unscaled `5/10/2/6`.
With the implementation in place, `H2WireBackendTest` (98 tests) is green and
the full JUnit suite is green.

### Review revisions

Round 1 (coder↔tester) corrected test mechanics only:

- **Page size.** `PagePolicy.PAGE_ROWS` is 2, so the first page of the decimal
  aggregate holds 2 rows. The scenario now drains the result with
  `collectColumns(...)` before asserting 4 rows and the values; the
  decimal-scale assertions still cover every decimal column and cell. The
  identity strings, the scale rule, and the original red capture are
  unchanged.

Round 2 (2026-12-15, task `java-decimal-aggregate-scale`) is the corrected
decimal rule. The 2026-12-14 assumption that a value wider than the column's
`decimal_digits` is non-representable ("no captured case") was disproved:
`SUM` over a `DECIMAL(10,2)` revenue column yields 850.25 while H2 reports
scale 0, so the derived digits are now widened to the values' actual scale
before any cell is emitted, and only a value whose own scale exceeds 38 stays
a sample error. The integral-aggregate scenario (`C2`, digits 0) and its
pinned `5/10/2/6` are unchanged.

## Replay acceptance plan

Run from the lane worktree root in PowerShell.

```powershell
mvn -B -q -f samples\java-sample\pom.xml package -DskipTests
cargo run -q -p client-simulator -- replay --scenario power-bi-import --manifest test-data\power-bi\scenarios.json --direct --library --sidecar "java -jar samples\java-sample\target\java-sidecar.jar" --summary --strict
cargo run -q -p client-simulator -- replay --scenario power-bi-direct-query --manifest test-data\power-bi\scenarios.json --direct --library --sidecar "java -jar samples\java-sample\target\java-sidecar.jar" --summary --strict
cargo run -q -p client-simulator -- replay --scenario power-bi-direct-query-catalog --manifest test-data\power-bi\scenarios.json --direct --library --sidecar "java -jar samples\java-sample\target\java-sidecar.jar" --summary --strict
mvn -B -q -f samples\java-sample\pom.xml test "-Dtest=CatalogIdentityTest,H2WireBackendTest"
mvn -B -q -f samples\java-sample\pom.xml test
```

Measured before the sample fixes (this branch, 2026-12-14):

| Scenario | PASS | unasserted | DIFF | PENDING | FAIL |
|---|---|---|---|---|---|
| import | 226 | 53 | 0 | 2 | 0 |
| direct-query | 392 | 1 | 4 | 2 | 0 |
| direct-query-catalog | 252 | 0 | 2 | 3 | 0 |

The four DirectQuery DIFFs are the four `SQLGetData(SQL_C_DOUBLE)` cells on C2
(`110`, `160`, `294`, `348`, `HY000` decimal scale `-1`). `349-fetch` is the one
unasserted step: before curation it returned `SQL_SUCCESS` where the capture
says `SQL_NO_DATA`, and the fixture now leaves its return unasserted. The two
catalog DIFFs are `119-fetch` (`SQL_NO_DATA` for
`SQLTablesW("%", "", "", "")`) and its consequent `120-get_data_1_c_wchar`.

Required final counts after all three changes:

| Scenario | PASS | unasserted | DIFF | PENDING | FAIL |
|---|---|---|---|---|---|
| import | 226 | 53 | 0 | 2 | 0 |
| direct-query | 396 | 1 | 0 | 2 | 0 |
| direct-query-catalog | 254 | 0 | 0 | 3 | 0 |

The one DirectQuery unasserted step is `349-fetch`. The simulator counts an
unasserted step as PASS (`report.rs`), which is why PASS stays 396 rather than
dropping to 395. `tools/client-simulator/tests/replay_direct.rs` pins
DirectQuery `pass = 396`, `unasserted = 1`, `diff = 0`, `pending = 2`; the
catalog counts are pinned by `replay_catalog.rs` and the phase-4 spec.

## Host-normalizer diagnosis (correction to the task brief)

The brief attributes the C2 type difference to a host gap: that
`SQLExecDirectW` forwards a nested `{ fn convert("quantity", SQL_FLOAT) }`
unchanged. The evidence on this branch does not support that:

- `sdk/src/odbc/sql_normalize/mappings.rs` recognizes an escape after skipping
  spaces inside the brace (`escape_span`/`map_escape`), maps `fn convert` with
  `sql_float` to `CAST(expr AS DOUBLE PRECISION)` (`CONVERT_TYPES`), and recurses
  into nested escapes. Both ANSI and wide entrypoints normalize
  (`ffi/statement.rs`).
- The JUnit probe with the raw escape fails in H2's own escape processor
  (`HY004 Unknown data type: "SQL_FLOAT"`), so the replay could not have reached
  data retrieval if the raw text had crossed the wire.
- The normalized text `sum(CAST("quantity" AS DOUBLE PRECISION))` reproduces
  the exact observed wire cell: column C2 `DECIMAL`, `decimal_digits` 0, value
  scale `-1`.

The actual cause is H2's type inference for `SUM` over a double-precision
expression, which the sample's decimal normalization already covers. No host
change and no `docs/archive/deferred.md` host-normalizer entry are warranted; the
brief's proposed entry would misdirect a lane-1 task. The architect should
confirm this correction.

## Replay classification and plan

- `DriverApi` methods needed: none; this task does not touch the harness.
- New `ScenarioDefinition`s: none. Every scenario is an in-process JUnit test,
  so none carries a `replay`/`portability` value. Classification for all three
  scenarios is **n/a** (not `flex`, not `portable`, not `dm`, not `server`);
  nothing enters the golden replay set or `PENDING_REPLAY`.
- `REQUIRED_SCENARIOS` entries added or removed: none.
- `PENDING_REPLAY` entries added or removed: none.
- The simulator stays a gap finder, not a required tier. The fixture curation
  changes `replay_direct.rs` counts only; it adds no harness scenario and no
  `test-data/expected/*` change.
- Per-scenario outcome, before implementation: scenarios 1 and 3 are red as
  listed above; scenario 2 is green before and after.
- Per-scenario outcome, after implementation: all three run green; the replay
  counts are the table above.

## Conflicts / pending

- **`TableType` and the enumeration.** The reference conditions only on
  *CatalogName* (SQL_ALL_CATALOGS) and the empty *SchemaName*/*TableName*; it
  does not make *TableType* a condition. The fixture follows that: `("%", "",
  "", "")`, `("%", "", "", "TABLE")`, and `("%", "", "", null)` all return the
  one catalog row, while a non-empty schema/table or a catalog other than
  exactly `"%"` keeps the ordinary pattern/value-list semantics. The captured
  call has an empty *TableType*, which is one of the enumerated shapes.
- **Host-normalizer correction.** See above: the observed decimal defect is
  H2's `SUM` type inference, not host pass-through. No deferred entry is added.
- **`SQL_ATTR_METADATA_ID`.** Unchanged from `java-catalog-identity` for this
  fixture: the scenarios assume the default `SQL_FALSE` and set no attribute;
  phase 5 adds attribute support and `SQL_TRUE` identifier semantics to the
  Java full backend (`docs/test-specs/phase-5/sql-attributes.md`).
- No SQL Server capture, reference ambiguity, `test-data/expected/*`, SQL
  Server baseline, mock, harness, `sdk/`, or `proto/` change is involved.
