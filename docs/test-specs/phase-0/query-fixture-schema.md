# Query fixture schema and typed comparator (Phase 0)

This spec covers task `0-query-fixture-schema`: the query-baseline document
grows a `schemaVersion: 2` shape (per-column typeCode/columnSize/
decimalDigits/nullable, JSON `null` cells, a case-level `readAs`, and optional
`parameters`), and the `--queries` runner binds parameters, asserts result
metadata before reading rows, reads `SQL_C_WCHAR` as well as `SQL_C_CHAR`, and
compares NULL cells. `schemaVersion: 1` stays loadable and runnable unchanged.

This slice adds **no SQL Server capture**, **no baseline or CSV change**, and
**no mock change**. The edge-case scenario matrix, the recapture, and the mock
`GOLDEN_CASES` mirroring are task `0-query-fixture-cases`. No CLI flag is
added: `readAs` and `parameters` live in the fixture document.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17

## Reference digest

Verbatim from the page above, fetched once on 2026-12-13. Do not paraphrase.
Only the rows this fixture exercises are copied; the page's remaining SQLSTATE
rows cover conversion and async paths this tier does not assert.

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
character when returning character data to \**TargetValuePtr*.
\**TargetValuePtr* must therefore contain space for the null-termination
character, or the driver will truncate the data.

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

The reference leaves `SQL_C_CHAR`/`SQL_C_WCHAR` conversion and the 256-byte
part size to the application; the harness picks them. The result metadata
assertions are not from this page: they follow the host's own
`SQLNumResultCols`/`SQLDescribeCol` behavior recorded in
`.claude/rules/odbc-behavior.md` (host-local IRD reads; `SQL_NO_NULLS` 0,
`SQL_NULLABLE` 1; `DataTypePtr`, `ColumnSizePtr`, `DecimalDigitsPtr`,
`NullablePtr`), not a capture.

## Document schema

The loader accepts both versions. Only the public model below is contract;
the raw serde records are internal and may change.

### `schemaVersion: 1` (checked in today)

```json
{
  "schemaVersion": 1,
  "cases": [
    {
      "name": "country_revenue",
      "sql": "select c.country, sum(o.total) from customers c join orders o ...",
      "ordered": true,
      "columns": ["country", "revenue"],
      "rows": [["CA", "50.25"], ["DE", "300.00"]]
    }
  ]
}
```

- `columns` are strings, `rows` cells are strings; no `null`, no `readAs`,
  no `parameters`.
- Mapping into the public model: each column becomes
  `QueryColumn { name, metadata: None }`; each cell becomes `Some(text)`;
  `read_as` is `ReadMode::Char`; `parameters` is empty.
- `--dm` query coverage and the parameter tier both consume `QueryCase`. They
  read the checked-in v1 document, so they keep seeing all-text columns and
  non-NULL cells. `--dm` maps `Some(text)` back to text (v1 validation makes
  every cell non-NULL), so it keeps working; parameter-tier rows keep using
  `compare_rows`.

### `schemaVersion: 2`

```json
{
  "schemaVersion": 2,
  "cases": [
    {
      "name": "typed_case",
      "sql": "select country, revenue from sales where customer_id = ? and country = ?",
      "ordered": true,
      "readAs": "wchar",
      "parameters": [
        { "number": 1, "valueType": -16, "parameterType": 4,
          "columnSize": 10, "decimalDigits": 0, "value": { "integer": 3 } },
        { "number": 2, "valueType": 1, "parameterType": 12,
          "columnSize": 20, "decimalDigits": 0, "value": { "text": "CA" } }
      ],
      "columns": [
        { "name": "country", "typeCode": 12, "columnSize": 20,
          "decimalDigits": 0, "nullable": false },
        { "name": "revenue", "typeCode": 8, "columnSize": 15,
          "decimalDigits": 2, "nullable": true }
      ],
      "rows": [["CA", "50.25"], ["DE", null]]
    }
  ]
}
```

- Every column is an object with exactly `name`, `typeCode` (SQLSMALLINT),
  `columnSize` (non-negative SQLULEN), `decimalDigits` (SQLSMALLINT), and
  `nullable` (bool).
- Every row cell is a string or JSON `null`. `null` is a cell and counts
  toward the row width.
- Optional case-level `readAs`: `"char"` or `"wchar"`; default `"char"`.
- Optional case-level `parameters`: the existing parameter-baseline binding
  record exactly — `number` (1-based SQLUSMALLINT), `valueType` (SQLSMALLINT),
  `parameterType` (SQLSMALLINT), `columnSize` (SQLULEN), `decimalDigits`
  (SQLSMALLINT), and `value`, one typed-object variant
  (`text`/`integer`/`double`/`timestamp`). Reuse
  `parameter_baselines::{ParameterValue, ParameterBinding}` and its parser;
  do not add a second binding format.

### Public model

```rust
pub struct ColumnMetadata {
    pub type_code: SQLSMALLINT,   // typeCode
    pub column_size: SQLULEN,     // columnSize
    pub decimal_digits: SQLSMALLINT, // decimalDigits
    pub nullable: bool,           // nullable
}

pub struct QueryColumn {
    pub name: String,
    pub metadata: Option<ColumnMetadata>, // None in v1, Some in v2
}

pub enum ReadMode { Char, Wchar } // Default = Char

pub struct QueryCase {
    pub name: String,
    pub sql: String,
    pub ordered: bool,
    pub columns: Vec<QueryColumn>,
    pub expected: Vec<Vec<Option<String>>>, // None = expected SQL_NULL_DATA
    pub read_as: ReadMode,
    pub parameters: Vec<ParameterBinding>,
}

pub fn parse_query_cases(text: &str) -> Result<Vec<QueryCase>, String>;
pub fn load_query_cases(path: &Path) -> Result<Vec<QueryCase>, String>;
pub fn query_cases() -> Result<Vec<QueryCase>, String>; // checked-in path
pub fn compare_query_rows(
    actual: &[Vec<Option<String>>],
    expected: &[Vec<Option<String>>],
    ordered: bool,
) -> Result<(), String>;
```

`compare_rows` keeps its existing `&[Vec<String>]` signature for the parameter
tier and `--dm`. `compare_query_rows` is the NULL-aware query comparator.
Derives: `Debug` everywhere; `Clone`; `PartialEq` on `ColumnMetadata`,
`QueryColumn`, `ReadMode`, and `QueryCase`; `Copy`/`Eq` on `ReadMode`.

## Validation rules

The loader rejects, with a message naming the case (or the document):

- an unsupported `schemaVersion` (anything other than 1 or 2);
- `v1` with an object column, a `null` cell, `readAs`, or `parameters`
  (presence is rejected, whatever the value);
- `v2` with a string column, or a column object missing any of the four
  metadata fields;
- an unknown `readAs` value;
- a `null` cell where the schema forbids it (v1);
- a ragged row (a `null` counts as a cell);
- duplicate case names;
- a parameter `number` below 1, or a duplicate parameter `number` in a case;
- the existing empty-name, empty-sql, and no-columns checks.

`ParameterValue::parse` remains the authority for a binding's single typed
variant; a malformed or ambiguous value is rejected as it is today.

## Runner sequence and assertions

Per case, in this order:

1. Allocate ENV, set `SQL_ATTR_ODBC_VERSION`, allocate DBC, `SQLDriverConnect`
   (unchanged).
2. Allocate the statement.
3. For each `case.parameters` entry in order, call
   `DriverApi::bind_parameter_value(stmt, &binding)`. Require
   `SQL_SUCCESS`; otherwise fail with the return code and statement
   diagnostics. Binding happens before execution, matching
   `SQLBindParameter`'s APD contract.
4. `SQLExecDirect` with `SQL_NTS` (unchanged); `SQL_SUCCESS` or
   `SQL_SUCCESS_WITH_INFO` accepted.
5. `SQLNumResultCols`: require `SQL_SUCCESS` and a count equal to
   `case.columns.len()`. Asserted for both versions, because the column count
   is known even in v1.
6. For every column `1..=n`, when `metadata` is `Some`:
   `SQLDescribeCol(stmt, column, 256, false)` must return `SQL_SUCCESS`, and
   `name`, `DataTypePtr`, `ColumnSizePtr`, `DecimalDigitsPtr`, and
   `NullablePtr` must equal the fixture. `nullable: true` maps to
   `SQL_NULLABLE` (1), `false` to `SQL_NO_NULLS` (0); `SQL_NULLABLE_UNKNOWN`
   (2) is a mismatch. A truncation warning (`01004`) is a failure because the
   fixture names fit 256 bytes. With `metadata: None` (v1) the describe step
   is skipped; only the count assertion from step 5 applies.
7. Fetch rows; on `SQL_NO_DATA` stop. On any other failure, report the return
   code and diagnostics. Read every column once per row and compare with
   `compare_query_rows(actual, &case.expected, case.ordered)`.

## Null semantics

`expected[i][j] == None` means the driver must report `SQL_NULL_DATA` in the
indicator for that cell (return `SQL_SUCCESS`, no 22002 because the harness
always passes a non-null indicator pointer). A non-NULL actual for an expected
`null` is a failure, and a NULL actual for an expected string is a failure.
Two `None` cells compare equal. Non-NULL cells keep the existing comparison:
trimmed numeric equality within `1e-9`, boolean normalization
(`true`/`1`, `false`/`0`), then exact text.

## Read modes

- `char` (default): the current `SQL_C_CHAR` path — `SQLGetData` with a
  256-byte `VALUE_BUFFER_LENGTH`, the part-read loop, and the `01004`
  assertion after `SQL_SUCCESS_WITH_INFO`.
- `wchar`: `SQL_C_WCHAR` (`-8`) with the same 256-byte buffer. The
  `DriverApi::get_data` helper decodes ANSI only, so the wchar path uses
  `DriverApi::get_data_bytes` and decodes the returned bytes as UTF-16LE up to
  the first NUL code unit. Its indicator is a byte count (the host's
  `SQL_C_WCHAR` rule). The same part-read loop, `MAX_PARTS_PER_VALUE` guard,
  and `01004` assertion apply.

## Parameter binding

`parameters` reuse the parameter tier's binding builder; the runner adds no
new binding format. Bindings are case-scoped (each case gets a fresh
statement) and are applied before `SQLExecDirect`, so the execute snapshot
carries them. A v1 case has no parameters and binds nothing.

## 256-byte part-read check

Both read modes keep `VALUE_BUFFER_LENGTH = 256` and
`MAX_PARTS_PER_VALUE = 1024`. A `SQL_SUCCESS_WITH_INFO` from `SQLGetData` must
carry `01004` on the statement's first diagnostic record; any other state is
a failure. Concatenating the parts must reproduce the expected text exactly
(after the existing comparison rules). The guard fails a sidecar that never
completes a part read instead of looping forever.

## Scenarios (one line per test in `test-harness/tests/query_fixture_schema.rs`)

- `checked_in_v1_baseline_loads_with_three_cases_and_no_metadata` — the checked-in document still parses as three v1 cases, every column has `metadata: None`, every cell is `Some`, `read_as == Char`, and `parameters` is empty.
- `load_query_cases_reads_the_checked_in_v1_path` — the path loader returns the same three cases.
- `v1_text_columns_and_cells_map_into_the_new_model` — a small inline v1 document maps strings to `QueryColumn { metadata: None }` and cells to `Some(text)`.
- `v2_document_parses_object_columns_nulls_read_as_and_parameters` — v2 parses object columns, a `null` cell, `readAs: "wchar"`, and reused `ParameterBinding` values.
- `v2_read_as_defaults_to_char` — a v2 case without `readAs` loads as `ReadMode::Char`.
- `unsupported_schema_version_is_rejected` — versions 0 and 3 are rejected.
- `v1_object_columns_are_rejected` — v1 with a metadata column object is rejected.
- `v1_null_cells_are_rejected` — v1 with a `null` cell is rejected.
- `v1_read_as_is_rejected` — v1 with `readAs: "char"` is rejected.
- `v1_parameters_are_rejected` — v1 with a parameters array is rejected.
- `v2_string_columns_are_rejected` — v2 with string columns is rejected.
- `v2_columns_missing_metadata_fields_are_rejected` — removing any one of `typeCode`, `columnSize`, `decimalDigits`, `nullable` is rejected.
- `unknown_read_as_is_rejected` — `readAs: "bytes"` is rejected.
- `ragged_rows_are_rejected` — a short row and a one-`null` row against two columns are rejected.
- `duplicate_case_names_are_rejected` — two cases with one name are rejected.
- `parameter_numbers_must_be_one_based_and_unique` — number 0 and a duplicate number 1 are rejected.
- `empty_name_empty_sql_and_no_columns_are_rejected` — blank name, blank sql, and an empty columns list are rejected.
- `expected_null_requires_a_null_actual` — an expected `None` with an actual `Some` fails.
- `expected_text_requires_a_text_actual` — an expected `Some` with an actual `None` fails.
- `matching_null_cells_compare_equal` — `None` against `None` succeeds.
- `non_null_cells_keep_the_existing_comparison_rules` — numeric/boolean normalization still passes and an exact-text mismatch still fails.
- `unordered_comparison_ignores_row_order_with_nulls` — unordered rows containing `None` compare independent of order.

## Expected outcomes

| Case | Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- | --- |
| v1/v2 load | `parse_query_cases`/`load_query_cases` | `Ok` | n/a | model per table above |
| invalid document | `parse_query_cases` | `Err` | n/a | rejected per validation rules |
| execute | `SQLExecDirect` | `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO` | n/a | diagnostics only on failure |
| metadata | `SQLNumResultCols` | `SQL_SUCCESS` | n/a | count equals `columns.len()` |
| metadata (v2) | `SQLDescribeCol` | `SQL_SUCCESS` | n/a | name/typeCode/columnSize/decimalDigits/nullable equal |
| part read | `SQLGetData` | `SQL_SUCCESS_WITH_INFO` | 01004 | only on a non-final part |
| final read | `SQLGetData` | `SQL_SUCCESS` | n/a | assembled text equals expected |
| NULL cell | `SQLGetData` | `SQL_SUCCESS` | n/a | indicator `SQL_NULL_DATA`, cell `None` |
| end | `SQLFetch` | `SQL_NO_DATA` | n/a | loop ends |
| mismatch | `compare_query_rows` | `Err` | n/a | NULL/text and value mismatches |

## Replay plan

- `DriverApi` methods needed: existing `bind_parameter_value`, `exec_direct`,
  `num_result_cols`, `describe_col`, `fetch`, `get_data`, `get_data_bytes`,
  `get_diag_rec`. No new harness method.
- Replay test location and scenario filter: no function-baseline scenarios
  change. The existing `query_baseline_replay::golden_queries_against_the_mock`
  and the `--queries` tier continue to replay the three checked-in v1 cases.
  The new red tests are `cargo test -p flex-odbc-test-harness --test
  query_fixture_schema`.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Scenario classification: this slice adds no `ScenarioDefinition`, so there
  are no new `replay`/`portability` values to classify. The three existing
  checked-in query cases remain the golden set and replay green; the next task
  owns the v2 edge-case matrix and its classification.
- Assertions: loader/model assertions in `query_fixture_schema.rs`, plus the
  existing `compare_rows` behavior for the parameter and `--dm` tiers.

## Scope and out of scope

In scope: the v2 schema, dual-version loader/validation, the NULL-aware
comparator, `readAs`, parameter binding in the runner, result metadata
assertions, and the preserved 256-byte part-read/`01004` check.

Out of scope (task `0-query-fixture-cases`): the edge-case query matrix,
SQL Server recapture, `test-data/expected/*` regeneration, and mock
`GOLDEN_CASES` mirroring. Also out of scope: new CLI flags, function-baseline
scenarios, and any change under `sdk/`, `proto/`, `samples/`, `scripts/`,
`tools/sqlserver-baseline/`, or `.claude/`.

## Acceptance commands

```powershell
cargo test -q -p flex-odbc-test-harness --test query_fixture_schema -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test query_baseline_replay -- --test-threads=1
cargo run -q -p flex-odbc-test-harness -- --library --queries
```

The last command is the acceptance gate: the three checked-in v1 cases still
pass. `cargo test` builds the mock sidecar the SDK tier spawns.
