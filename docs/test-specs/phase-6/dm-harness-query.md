# DM tier: exec, metadata, fetch, and truncation coverage (Phase 6)

Task: `6-dm-harness-query`. Branch: `feat/dm-harness-query`.

Scope: second slice of the roadmap's required Driver Manager tier
(`docs/roadmap.md`, "Driver Manager end-to-end testing"). It extends the
opt-in `flex-odbc-test-harness --dm --dsn <name>` run from the connect
lifecycle to the roadmap's flow: `SQLExecDirect` -> result-set metadata ->
mixed `SQLBindCol` -> `SQLFetch` -> `SQLGetData`, plus NULL handling and
truncation, all through `odbc32.dll`. `scripts/test.ps1` stays hermetic and
DM-free.

This fixture is host-internal: there is no new SQL Server capture and no new
driver behavior. The oracle is the checked-in
`test-data/expected/query-baselines.json` (the same rows the hermetic
`--queries` tier uses), the ODBC reference's return-code and SQLSTATE rules
for the statement calls, and the Rust sample's fixed result schemas. No
scenario, `REQUIRED_SCENARIOS`, baseline, `PENDING_REPLAY`, mock-sidecar, or
`tools/sqlserver-baseline` change; no odbc-tester.

Normative sources, in order: the roadmap DM section, the descriptor and
statement rules already frozen in `.claude/rules/odbc-behavior.md`, the ODBC
reference pages for the statement calls (for example
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17,
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17,
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17),
and the frozen decisions below. The prerequisite spec is
`docs/test-specs/phase-6/dm-harness-mode.md`; this task supersedes its
"no statement handle" boundary but not its skip/fail contract.

## Deliverables

- `test-harness/src/dm.rs` (or a `query` submodule beside it): Driver
  Manager wrappers for the statement entrypoints and the query-coverage run.
  It may reuse `crate::query_baselines::{query_cases, compare_rows}`.
- `test-harness/src/main.rs`: `--dm` runs the lifecycle and then the query
  coverage; no new flag. Usage text updated.
- Hermetic tests under `test-harness/tests/` and/or `#[cfg(test)]` for the
  new pure helpers. They must never load `odbc32.dll` or touch the registry.
- `DEVELOPMENT.md`: the DM tier now covers the query flow.
- `docs/deferred.md`: every DM-only gap the run exposes, and the not-yet-wired
  CI provisioning job stays open.

## Frozen decisions

### One mode, one run

- The flag stays `flex-odbc-test-harness --dm --dsn <name>`. It still exits 0
  on pass or skip and 1 on failure. The CLI conflicts and `--dsn` requirement
  are unchanged, so `test-harness/tests/dm_cli.rs` needs no new case unless the
  coder adds one.
- One environment and one connection serve the whole run. The existing
  lifecycle steps and their `PASS` lines stay in order; statement/query
  coverage runs between `PASS  SQLConnectW` and `PASS  SQLDisconnect`.
- Skip versus fail is unchanged: only a non-Windows host, an `odbc32.dll` load
  failure, or `SQLConnectW` failing with `IM002`/`IM003` in the first
  diagnostic record skip. Once connected, every statement, metadata, bind,
  fetch, or conversion error is `FAIL <step>: <SQLSTATE> <message>` from the
  first diagnostic on the failing handle and exits 1. Never widen the skip set.
- Cleanup after a failure is best effort, in order: free any live statement,
  disconnect when connected, free the DBC, free the ENV, ignoring return codes.
- `FLEX_ODBC_SAMPLE_DATA` is set to the harness data directory when unset,
  exactly as the lifecycle run already does. `FLEX_ODBC_CONFIG` is never
  touched.

### Query cases and row oracle

- The three cases from `query_cases()` (`country_revenue`, `customer_types`,
  `order_types`) are executed with the ANSI `SQLExecDirect` and `SQL_NTS`.
  Every cell is read with `SQLGetData(SQL_C_CHAR, 256)` in column order using
  the existing part-read loop, and the accumulated rows are compared with the
  case's expected rows through `compare_rows`. This is the same oracle and the
  same normalization as the hermetic `--queries` tier.
- After each successful execute, `SQLRowCount` reports `-1` for these
  non-empty SELECTs.
- Allocate one statement handle per case and free it with
  `SQLFreeHandle(SQL_HANDLE_STMT)` before the next case, so no open cursor
  crosses a case.

### Result-set metadata

Through the DM, for each query case:

- `SQLNumResultCols` equals the expected column count.
- `SQLDescribeCol` for each column returns the expected baseline column name,
  a type code other than `SQL_UNKNOWN_TYPE`, a positive column size, and a
  nullable flag of 0 or 1.
- `SQLColAttribute` reports `SQL_DESC_COUNT` equal to the count,
  `SQL_DESC_NAME` equal to the expected name, and a positive
  `SQL_DESC_DISPLAY_SIZE`.
- The wide form is checked once: `SQLExecDirectW` (UTF-16 SQL) on a case whose
  SQL and column names are ASCII, then `SQLDescribeColW` names and
  `SQLColAttributeW` `SQL_DESC_NAME` equal the expected names (the wide
  `StringLengthPtr` is the untruncated byte count).

### Mixed binding, NULL, and truncation

- Mixed flow on `customer_types`: bind `customer_id` as `SQL_C_LONG`,
  `active` as `SQL_C_BIT`, and `rating` as `SQL_C_DOUBLE` with
  `SQLBindCol`; read `name`, `country`, `created_at`, and `credit_limit` with
  `SQLGetData(SQL_C_CHAR)`. The assembled text row must equal the baseline
  row. Each fixed binding's indicator is the C type's size, and the bound
  values match the baseline cells (ids and bits exactly, the double within the
  baseline comparison tolerance).
- `SQLGetData` on a bound column: the ODBC 2.x Driver Manager screens it with
  `SQL_ERROR`/`07009`; the ODBC 3.x DM reaches the driver, which reads the cell
  (the direct-ABI rule). Accept either, and print a `NOTE` for the 3.x path.
  Record the observed behavior in `docs/deferred.md`.
- NULL: `select cast(null as int) as nullable_value` with no binding returns
  one row; `SQLFetch` is `SQL_SUCCESS`, `SQLGetData(SQL_C_CHAR)` is
  `SQL_SUCCESS` with indicator `SQL_NULL_DATA`, and the next read of that
  column is `SQL_NO_DATA`. Re-execute the query, bind the column as
  `SQL_C_LONG`, fetch, and confirm the indicator is `SQL_NULL_DATA` and the
  data buffer is untouched.
- `SQLGetData` right truncation: reading a `name` value with `SQL_C_CHAR` and
  `BufferLength` 4 returns `SQL_SUCCESS_WITH_INFO` with `01004` on the first
  part and `SQL_SUCCESS` on the last, and the assembled text equals the
  baseline value.
- Bound right truncation: binding `name` as `SQL_C_CHAR` with
  `BufferLength` 4 makes `SQLFetch` `SQL_SUCCESS_WITH_INFO` with `01004`; the
  buffer holds at most three bytes plus its NUL and the indicator is the full
  untruncated byte length.
- Wide truncation: `SQLGetData(SQL_C_WCHAR)` with `BufferLength` 4 bytes on a
  `name` value part-reads and assembles to the expected UTF-16 text.
- Wide metadata truncation: execute
  `select name as [😀ab] from customers where 1 = 0` and call
  `SQLDescribeColW` with `BufferLength` 2 units. It returns
  `SQL_SUCCESS_WITH_INFO` with `01004`, `NameLengthPtr` is 4 units, and the
  buffer holds only the NUL terminator: the copy does not split the surrogate
  pair.

### DM-only gaps

- A behavior that differs from the direct-ABI rule is a DM-only gap. Print a
  `NOTE` beside the failing expectation, keep the run's exit code honest for
  genuine coverage failures, and record the observation in `docs/deferred.md`
  with the call, the observed return code/SQLSTATE, and the direct-ABI rule it
  differs from. Do not hide a gap by relaxing an expectation.
- The known 2.x-DM bound-column `SQLGetData` `07009` is expected; the 3.x DM
  path returns the direct-ABI success instead, with a `NOTE`.

## Acceptance

- `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`, and
  `.\scripts\test.ps1` are green. `scripts/test.ps1` does not invoke the DM.
- `.\scripts\test-dm.ps1 -Provision` passes the lifecycle and the query
  coverage through `odbc32.dll` against the staged Rust sample sidecar, and
  removes every registry key and value it created.
- A second `.\scripts\test-dm.ps1` with those keys removed prints `SKIP:` and
  exits 0; so does `flex-odbc-test-harness --dm --dsn <unregistered>`.
- Hermetic unit/CLI tests run without `odbc32.dll` or the registry.

## Out of scope

- Diagnostics coverage: `SQLGetDiagRec`/`SQLGetDiagField` record walking and
  disconnect/cleanup diagnostics — task `6-dm-harness-diagnostics`.
- Catalog functions (`SQLTables`/`SQLColumns`/`SQLGetTypeInfo`/`SQLGetInfo`)
  through the DM; the other tiers already cover them and the roadmap flow here
  is execute -> result metadata -> fetch.
- Row-wise/array binding, `SQLMoreResults`, prepared `SQLExecute`/parameter
  binding through the DM, and unixODBC.
- The required CI job on a provisioned Windows runner; the open item in
  `docs/deferred.md` stays open.
