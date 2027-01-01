# Query fixture portable SQL (Phase 0)

This slice rewrites the query-fixture case SQL to the SQL Server / H2 common
subset so every cross-implementation case executes verbatim in the Java sidecar's
H2 database, then re-captures from SQL Server and mirrors a new case-level
`execAs` option through the capture tool, the loader, and the replay executor.

The eight case names and the host behaviors stay fixed: NULL/min/max/zero/empty
in one row, the `SQL_C_CHAR` 256-byte `01004` part read, `SQL_C_WCHAR` accented
and surrogate-pair emoji text, and host pagination at `PAGE_SIZE = 500` (the
147-row `many_rows` case fits one page). There is **no** `sdk/`, `proto/`, or
`samples/` change. The mock
(`test-harness/src/bin/mock_sidecar.rs`) is the coder's mirror and stays red
here.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17

## Reference digest

This slice changes fixture SQL text, not any ODBC entrypoint. The
**SQLExecDirect** contract the fixture exercises is unchanged and is already
established by the earlier query specs; the rows below restate it for
orientation (the page also covers bound-parameter, cursor, and async paths this
tier does not assert). The normative references for this slice are the dialect
decisions below.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NEED\_DATA,
SQL\_STILL\_EXECUTING, SQL\_ERROR, SQL\_NO\_DATA, SQL\_INVALID\_HANDLE, or
SQL\_PARAM\_DATA\_AVAILABLE.

### SQLSTATE

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01004 | String data, right truncated | String or binary data returned for an input/output or output parameter resulted in the truncation of nonblank character or non-NULL binary data. If it was a string value, it was right-truncated. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07006 | Restricted data type attribute violation | The data value identified by the *ValueType* argument in **SQLBindParameter** for the bound parameter could not be converted to the data type identified by the *ParameterType* argument in **SQLBindParameter**. ... |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was positioned on the *StatementHandle* by **SQLFetch** or **SQLFetchScroll**. ... |
| 42000 | Syntax error or access violation | \*\*StatementText* contained a SQL statement that was not preparable or contained a syntax error. The user did not have permission to execute the SQL statement contained in \*\*StatementText*. |
| 42S02 | Base table or view not found | ... \*\*StatementText* contained a **SELECT** statement, and a specified table name or view name did not exist. ... |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the \*\*MessageText* buffer describes the error and its cause. |
| HY009 | Invalid use of null pointer | (DM) \*\*StatementText* was a null pointer. |
| HY090 | Invalid string or buffer length | (DM) The argument *TextLength* was less than or equal to 0 but not equal to SQL\_NTS. ... |
| HYC00 | Optional feature not implemented | The combination of the current settings of the SQL\_ATTR\_CONCURRENCY and SQL\_ATTR\_CURSOR\_TYPE statement attributes was not supported by the driver or data source. ... |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |

### Argument rules

*StatementHandle* [Input] Statement handle.

*StatementText* [Input] SQL statement to be executed.

*TextLength* [Input] Length of \*\*StatementText* in characters.

## Dialect reference and decisions

The cross-implementation target is H2 2.3.232 in **regular mode** (no
`MSSQLServer` compatibility), URL `jdbc:h2:mem:...;DATABASE_TO_LOWER=TRUE`, with
a `dbo` schema seeded from `test-data/customers.csv` (6 rows) and
`test-data/orders.csv` (7 rows). SQL Server's fixture tables use `INT`,
`VARCHAR`/`NVARCHAR`, `DECIMAL`, `DATETIME`, `BIT`, and `FLOAT`.

| Construct | SQL Server | H2 2.3.232 regular mode | Decision |
| --- | --- | --- | --- |
| `INT`, `VARCHAR(n)`, `DECIMAL(p,s)` | yes | yes | keep |
| `DOUBLE PRECISION` | synonym for `FLOAT(53)` | yes | use for the double cells (captured type stays `SQL_FLOAT` 6 / 53) |
| `BIT` | yes | alias of `BOOLEAN` | keep |
| `DATETIME` | yes | no (compatibility-mode only) | replace with the ODBC timestamp escape `{ts '...'}`; the SQL Server driver translates it, the host normalizer emits `TIMESTAMP '...'` for H2 |
| `N'...'` national literals | yes | yes (treated as a Unicode string) | use for accented/emoji text instead of `NCHAR(n)` concatenation |
| `CROSS JOIN`, `WHERE`, `ORDER BY` alias | yes | yes | use for `many_rows` |
| CTE / `option (maxrecursion 0)` | yes | no (`OPTION` is T-SQL) | removed |
| `REPLICATE` | yes | no (T-SQL scalar function) | replace with a literal |

The `{ts ...}` escape is ODBC SQL, not a second dialect: the capture executes it
on the SQL Server ODBC driver, and the host normalizer rewrites it to the ANSI
`TIMESTAMP '...'` literal that H2 accepts. The `scalar_edge_values` adaptation is
recorded in `docs/archive/deferred.md`.

## Exact SQL per changed case

- `many_rows` (147 rows): a deterministic three-way cross join of 3 customers ×
  7 orders × 7 orders. Every output column is integer, uniquely aliased, and in
  the `ORDER BY`; there is no CTE, recursion, `TOP`, `LIMIT`, or row-number
  function.
  ```sql
  select c.customer_id as customer_ref, o1.order_id as order_ref, o2.order_id as pair_ref from customers c cross join orders o1 cross join orders o2 where c.customer_id <= 3 order by customer_ref, order_ref, pair_ref
  ```
  First row `1,1001,1001`, last row `3,1007,1007`. Column metadata from the
  capture: all `typeCode` 4, `columnSize` 10, `decimalDigits` 0, `nullable`
  false. All 147 rows fit one `PAGE_SIZE = 500` page (`has_more` false); no
  fetch follows.
- `unicode_wchar` (`# readAs: wchar`, `# execAs: wchar`):
  ```sql
  select N'café' as accented_text, N'😀' as emoji_text
  ```
  One row: `café`, `😀` (the emoji is the UTF-16 surrogate pair
  `U+D83D U+DE00`). Captured columns are `SQL_WVARCHAR` (-9); `accented_text`
  `columnSize` 4, `emoji_text` 2, both non-nullable constants.
- `wide_text` (`# execAs: wchar`, `readAs` default char):
  ```sql
  select '<300×"abcdefghij">' as long_text, N'café' as accented_text
  ```
  `long_text` is a 300-character `varchar` literal (`columnSize` 300, type 12),
  forcing the 256-byte `SQL_C_CHAR` part read; `accented_text` is `SQL_WVARCHAR`
  (-9), `columnSize` 4, read as `SQL_C_CHAR`.
- `scalar_edge_values` (unchanged values, portable types):
  ```sql
  select cast(-2147483648 as int) as int_min, cast(2147483647 as int) as int_max, cast(0 as int) as int_zero, cast(null as int) as int_null, cast('' as varchar(10)) as text_empty, cast(null as varchar(10)) as text_null, cast(12345.67 as decimal(10,2)) as decimal_value, cast(null as decimal(10,2)) as decimal_null, cast(0.0 as double precision) as double_zero, cast(null as double precision) as double_null, cast(1 as bit) as bit_true, cast(null as bit) as bit_null, {ts '2024-01-02 03:04:05.123'} as ts_value, case when 1 = 0 then {ts '2024-01-02 03:04:05.123'} end as ts_null
  ```
  Type codes stay `[4,4,4,4,12,12,3,3,6,6,-7,-7,93,93]`; one row
  `-2147483648, 2147483647, 0, NULL, "", NULL, 12345.67, NULL, 0.0, NULL, 1,
  NULL, 2024-01-02 03:04:05.123, NULL`. `ts_value` is captured non-nullable.

The other four cases (`country_revenue`, `customer_types`, `order_types`,
`empty_result`) are already portable and were verified and left byte-identical
by the recapture.

## `execAs` wiring

- `# execAs: char|wchar` (default `char`) is parsed by
  `tools/sqlserver-baseline/QueryBaselines.cs`; `wchar` executes the SQL with
  `SQLExecDirectW` (UTF-16LE units + `SQL_NTS`) instead of the ANSI
  `SQLExecDirect` + code-page encoding. Other values are rejected.
- `QueryCaseRecord.ExecAs` serializes as `execAs` and is omitted when null.
- `test-harness/src/query_baselines.rs` adds `ExecMode { Char, Wchar }` on
  `QueryCase`, separate from `ReadMode` (so `wide_text` is exec-wide, read-char);
  v2 parses the optional field, v1 rejects it, and unknown values are rejected.
- `test-harness/src/query_baseline_replay.rs` sends `exec_as == Wchar` cases as
  UTF-16 (`encode_utf16`) through `DriverApi::exec_direct_w` and the rest through
  the ANSI `exec_direct`.

## Expected outcomes

| Case | Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- | --- |
| all non-`wchar` | `SQLExecDirect` | `SQL_SUCCESS` | n/a | fixture SQL, `SQL_NTS` |
| `unicode_wchar`, `wide_text` | `SQLExecDirectW` | `SQL_SUCCESS` | n/a | fixture SQL as UTF-16 + `SQL_NTS` |
| all | `SQLNumResultCols` | `SQL_SUCCESS` | n/a | count equals `columns.len()` |
| all | `SQLDescribeCol` | `SQL_SUCCESS` | n/a | name/typeCode/columnSize/decimalDigits/nullable equal the fixture |
| `scalar_edge_values` | `SQLFetch` then `SQLGetData` | `SQL_SUCCESS` | n/a | NULL → `SQL_NULL_DATA`, empty text `""` |
| `wide_text` | `SQLGetData(SQL_C_CHAR)` | `SQL_SUCCESS_WITH_INFO` then `SQL_SUCCESS` | 01004 on the non-final part | assembled `long_text` is 300 bytes; `café` matches |
| `unicode_wchar` | `SQLGetData(SQL_C_WCHAR)` | `SQL_SUCCESS` | n/a | `café` and `U+D83D U+DE00` match |
| `many_rows` | `SQLFetch` / page fetch | `SQL_SUCCESS` then `SQL_NO_DATA` | n/a | 147 ordered rows in one page |
| all | `compare_query_rows` | `Ok` | n/a | NULL-aware, numeric/boolean normalized |

## Replay plan

- `DriverApi` methods needed: the existing `exec_direct`, `exec_direct_w`,
  `num_result_cols`, `describe_col`, `fetch`, `get_data`, `get_data_bytes`,
  `get_diag_rec`. No new harness method.
- Replay test location and scenario filter:
  `test-harness/tests/query_baseline_replay.rs::golden_queries_against_the_mock`
  and `test-harness/tests/mock_bench.rs` drive `run_query_cases`; the
  cross-implementation gate is `cargo run -p flex-odbc-test-harness -- --library
  --queries --sidecar <mock>`.
- Case classification: query cases are fixtures, not `ScenarioDefinition`s, so
  there are no `replay`/`portability` values and no `PENDING_REPLAY` entries.
  All eight stay **golden**. Per-case outcome:
  - `country_revenue`, `customer_types`, `order_types`, `empty_result`: unchanged
    capture; replayed by the existing green mock path.
  - `many_rows`, `unicode_wchar`, `wide_text`, `scalar_edge_values`: the
    `query_fixture_schema` contract is green now; the mock-backed
    `mock_bench`/`golden_queries_against_the_mock` replay is **RED** until the
    coder mirrors the new SQL, the 147 rows in one `PAGE_SIZE = 500` page,
    `execAs`, and the `{ts}`/`TIMESTAMP` normalized spelling in `GOLDEN_CASES`.
- `REQUIRED_SCENARIOS` is unchanged (no function scenario is added).
- Assertions: `query_fixture_schema.rs` checks the document shape, metadata,
  `execAs`, the 147-row `many_rows` first/last rows, and the >256-byte and
  non-ASCII wide values.

## Acceptance commands

```powershell
dotnet build tools\sqlserver-baseline\SqlServerBaseline.csproj -c Release --nologo
dotnet run --project tools\sqlserver-baseline -c Release -- queries
cargo test -q -p flex-odbc-test-harness --test query_fixture_schema -- --test-threads=1
```

The recapture rewrote only the four changed case CSVs and `query-baselines.json`;
the other four CSVs are byte-identical. `query_fixture_schema` passes. Until the
coder updates the mock mirror, `--test mock_bench` and
`--test query_baseline_replay` stay red — the expected test-first state.

## Conflicts / pending

- The reference is silent on the driver-defined `SQLDescribeCol` metadata, so the
  SQL Server capture is the oracle. The `scalar_edge_values` capture delta
  (`ts_value` non-nullable) and the `unicode_wchar`/`wide_text` `columnSize`
  values come from the recapture and are mirrored by the mock, not contested;
  see `docs/archive/deferred.md`.
- H2 regular mode rejects `DATETIME` and T-SQL `OPTION`/`REPLICATE`; the cases
  now avoid them. `BIT` and `DOUBLE PRECISION` are common and preserve the
  captured types.
