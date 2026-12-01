# Query tier and CSV backend (Phase 2)

This spec defines a new cross-implementation tier: the harness `--queries` run
plus a CSV-backed sample backend for the Rust, C#, and Java samples. It is
**specification only**; the coder implements it. It is a separate tier from the
function replay: the function golden set stays at 27 and `REQUIRED_SCENARIOS` is
unchanged. The CSV expected files under `test-harness/data/expected/` are the
oracle, so no new SQL Server capture is needed.

The tier proves the execute → fetch → get-data path end to end through the ODBC
API, across language implementations, against real fixture data instead of the
synthetic demo rows.

## Reference

- SQLExecDirect:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17
- SQLFetch:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17
- SQLGetData:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
- SQLDisconnect:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldisconnect-function?view=sql-server-ver17
- SQLFreeHandle:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreehandle-function?view=sql-server-ver17

Behavior relied on:

- `SQLExecDirect` creates the result set and positions the cursor before the
  first row. `SQLFetch` advances one row (`SQL_SUCCESS`), returns `SQL_NO_DATA`
  past the end, and pulls a new `Page` from the sidecar when the buffered page
  reports `has_more`.
- `SQLGetData(..., SQL_C_CHAR, ...)` reads the current row's column. A value
  that does not fit returns `SQL_SUCCESS_WITH_INFO` / `01004`; the caller
  repeats the call for the same column until `SQL_SUCCESS`, concatenating the
  parts. `SQL_NULL_DATA` (`-1`) indicates a NULL.
- Fixture semantics: each expected file starts with a `# query:` line holding
  the exact SQL, followed by a header row and the expected result rows. The
  source files under `test-harness/data/` (`customers.csv`, `orders.csv`) are
  the input data; `test-harness/data/expected/*.csv` are SQL Server baselines.

## Data-source contract

The CSV backend loads data from a directory named by the environment variable
`FLEX_ODBC_SAMPLE_DATA`:

- The harness sets `FLEX_ODBC_SAMPLE_DATA` to `test-harness/data` (the value of
  `queries::data_dir()`), for every sidecar it spawns, in both `--library` and
  `--dll` modes. The setting belongs in `SidecarConfig` so it applies to the
  query tier and the lifecycle runs alike.
- The directory must contain `customers.csv` and `orders.csv`. The samples read
  these source files, not `expected/*.csv`; the expected files stay harness
  only.
- Missing/unset `FLEX_ODBC_SAMPLE_DATA`, a missing file, or a malformed file is
  a startup failure: the sidecar writes the reason to stderr and exits
  non-zero before serving frames (stdout must carry protocol frames only). The
  harness reports the sidecar as failed. Sample unit tests should inject the
  directory into the loader rather than depend on the process environment.

File format (mirrors `test-harness/src/queries.rs`):

- Comma-separated; fields are trimmed; blank lines and lines starting with `#`
  are ignored. No quoting and no embedded commas: fixture values must not
  contain commas.
- `customers.csv` header: `customer_id,name,country,created_at,credit_limit,active,rating`.
  Types: integer, text, two-letter text, ISO-8601 `YYYY-MM-DDTHH:MM:SSZ`,
  decimal with two fractional digits, boolean (`true`/`false`, `1`/`0`
  accepted), floating point.
- `orders.csv` header: `order_id,customer_id,revenue,order_ts,discount_rate,quantity,paid`.
  Types: integer, integer, decimal with two fractional digits, ISO-8601
  timestamp, floating point, integer, boolean.
- Errors: wrong header, wrong field count, non-numeric numbers, and invalid
  booleans/timestamps are reported with `file:line`.
- Money is summed exactly: parse to cents (integer), sum in cents, format with
  two decimals for output. Rating and discount-rate are parsed as finite
  floats and emitted as text.

Cursor and page contract (per `(connection_id, statement_id)`):

- `ExecDirect` parses the SQL, selects one of the three query cases (below),
  stores the full ordered result row list for the statement, and returns the
  `Result` metadata plus the **first page**.
- The page size is **2 rows** (or `max_rows` when it is non-zero and smaller
  than 2). `has_more` is true while rows remain after the returned slice.
- `Fetch` returns the next slice and updates `has_more`; when no rows remain it
  returns an empty `Page` with `has_more = false` (the host then returns
  `SQL_NO_DATA`).
- A new `ExecDirect` on the same statement replaces any previous cursor.
  `free_stmt`, `disconnect`, and `free_connect` drop the statement's or
  connection's cursors.
- Cells carry UTF-8 `value` bytes, `indicator = value.len()`, `null = false`.
  The fixture data has no NULLs, so no null cells are produced.

The three samples must implement identical results, parsing, case matching, and
page boundaries. Matching normalizes the received SQL (trim, collapse runs of
whitespace to one space, ASCII case-insensitive) against the exact strings
below plus the function-replay shapes in “Function-replay SQL the samples also
answer”. Any other SQL returns `SQL_ERROR` / `HY000` “unknown query” (the demo
backend fallback); the tier never sends unknown SQL, so sample unit tests cover
that path.

## Query cases and expected results

`queries::query_cases()` reads the SQL from each expected file’s `# query:` line
and returns the cases in the order country_revenue, customer_types, order_types
(order is irrelevant to the tier). Comparison is ordered (each case has
`ORDER BY`).

| Case | Expected file | Columns | Rows |
|---|---|---|---|
| `customer_types` | `test-harness/data/expected/customers.csv` | 7 | 6 |
| `order_types` | `test-harness/data/expected/orders.csv` | 7 | 7 |
| `country_revenue` | `test-harness/data/expected/country-revenue.csv` | 2 | 4 |

### customer_types

SQL:

```
select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id
```

Columns (in order): `customer_id`, `name`, `country`, `created_at`,
`credit_limit`, `active`, `rating`. Expected rows:

| customer_id | name | country | created_at | credit_limit | active | rating |
|---|---|---|---|---|---|---|
| 1 | Alice | US | 2023-01-15T10:30:00Z | 5000.00 | true | 4.5 |
| 2 | Bob | US | 2023-02-20T08:00:00Z | 2500.50 | true | 3.8 |
| 3 | Carol | CA | 2023-03-05T12:15:30Z | 7500.00 | false | 4.9 |
| 4 | Dan | DE | 2023-04-10T16:45:00Z | 1000.00 | true | 2.5 |
| 5 | Eve | FR | 2023-05-25T09:05:10Z | 3000.75 | true | 4.2 |
| 6 | Frank | US | 2023-06-30T23:59:59Z | 0.00 | false | 1.0 |

### order_types

SQL:

```
select order_id, customer_id, revenue, order_ts, discount_rate, quantity, paid from orders order by order_id
```

Columns: `order_id`, `customer_id`, `revenue`, `order_ts`, `discount_rate`,
`quantity`, `paid`. Expected rows:

| order_id | customer_id | revenue | order_ts | discount_rate | quantity | paid |
|---|---|---|---|---|---|---|
| 1001 | 1 | 120.50 | 2024-01-02T13:00:00Z | 0.05 | 3 | true |
| 1002 | 1 | 79.50 | 2024-01-03T14:30:00Z | 0.0 | 1 | true |
| 1003 | 2 | 200.00 | 2024-01-05T09:15:00Z | 0.1 | 2 | false |
| 1004 | 3 | 50.25 | 2024-01-07T18:45:00Z | 0.025 | 5 | true |
| 1005 | 4 | 300.00 | 2024-01-10T11:20:00Z | 0.0 | 10 | true |
| 1006 | 5 | 99.99 | 2024-01-12T20:00:00Z | 0.15 | 1 | false |
| 1007 | 5 | 0.01 | 2024-01-13T07:05:00Z | 0.0 | 1 | true |

### country_revenue

SQL:

```
select c.country, sum(o.revenue) as revenue from customers c join orders o on c.customer_id = o.customer_id group by c.country order by c.country
```

Columns: `country`, `revenue`. Expected rows, in ascending country order:

| country | revenue | Derivation |
|---|---|---|
| CA | 50.25 | Carol (3) order 1004 |
| DE | 300.00 | Dan (4) order 1005 |
| FR | 100.00 | Eve (5) orders 1006 (99.99) + 1007 (0.01) |
| US | 400.00 | Alice (1) 1001 (120.50) + 1002 (79.50), Bob (2) 1003 (200.00) |

Frank (customer 6, US) has no orders, so he contributes nothing. Exact-cent
sums are required; 99.99 + 0.01 must yield exactly 100.00, which is why revenue
is stored and summed in cents.

Comparison behavior (`queries::compare_rows` with `ordered = true`):

- Row count must match; each row must have the expected column count.
- Cell comparison trims both sides; numeric strings compare as `f64` with a
  `1e-9` tolerance (so `300.0` matches `300.00`); `true`/`1` and `false`/`0`
  normalize; other text is exact. Timestamps must therefore be emitted as
  `YYYY-MM-DDTHH:MM:SSZ`.
- `queries::compare_page` performs the same comparison for a raw `Page` proto
  (used by the fixture unit tests); the API-level tier accumulates text rows and
  calls `compare_rows`.

Column metadata is sent in `Result.Column` (names above; a sensible
`type_code`/`column_size`/`decimal_digits`/`nullable`, for example
`customer_id` 4/10/0/false, `name` -9/64/0/false, `country` 12/2/0/false,
`created_at` 93/23/3/false, `credit_limit` 3/10/2/false, `active` -7/1/0/false,
`rating` 8/53/0/false, `revenue` 3/10/2/false, `order_ts` 93/23/3/false,
`discount_rate` 8/53/0/false, `quantity` 4/10/0/false, `paid` -7/1/0/false,
`country_revenue.country` 12/2/0/false). Metadata values are **not asserted** in
this tier (see “Not covered”); names and column counts must be correct.

### Function-replay SQL the samples also answer

The CSV backend is not limited to the three query cases: so that the existing
`--replay` tier can run against the samples, each backend also recognizes the
function-baseline SQL shapes below with the same normalized matching. The mock
sidecar remains the function-replay oracle; the sample replay is an additional
cross-implementation check.

| Normalized SQL | Result |
|---|---|
| `""` (empty statement text) | success, empty result (no columns, no rows) |
| `select 1` | success, empty result (no columns, no rows); `SELECT 1 -- ignored` with `TextLength = 8` reaches the sidecar as `SELECT 1` |
| `select customer_id from customers order by customer_id` | 1 column, 6 rows (`1`..`6`) |
| `select name from customers order by customer_id` | 1 column, 6 rows (`Alice`..`Frank`) |
| `select customer_id, name from customers order by customer_id` | 2 columns, 6 rows |
| `select cast(null as int) as nullable_value` | 1 column, 1 NULL row |
| `select customer_id from customers where 1 = 0` | 1 column, 0 rows |

These results follow the same page contract (2 rows, `has_more`). With this
shape set in place, the function replay against all three samples is
**27 passed, 27 pending, 0 failed**; the same `--replay` run against the mock
produces the same totals and remains the oracle. A future function scenario
whose SQL is not in this table would make that sample's replay fail with
`HY000` until the table is extended.

## `--queries` procedure

Add a `--queries` flag to the harness CLI, alongside `--replay`. Semantics:

- No flags: the existing lifecycle run (`run_commands`), unchanged.
- `--replay`: function replay, unchanged.
- `--queries`: run the query tier against each configured sidecar.
- `--replay --queries`: run the replay, then the query tier.
- Sidecars come from repeated `--sidecar` arguments or
  `FLEX_ODBC_CONFORMANCE_SIDECARS`, exactly as today. In library mode the tier
  drives the linked SDK; in DLL mode it drives `--dll <path>`.

For each sidecar command, with `SidecarConfig::from_command(command)` active
(which also sets `FLEX_ODBC_SAMPLE_DATA`):

1. Print `queries against: <command>`.
2. For each `QueryCase` from `queries::query_cases()`:
   1. Allocate a fresh environment, set `SQL_ATTR_ODBC_VERSION` to
      `SQL_OV_ODBC3`, allocate a DBC, and `SQLDriverConnect` with a non-empty
      harness connection string (for example `DSN=queries;`). A failure
      reports the case plus `driver.diagnostics(...)` and fails the sidecar.
   2. Allocate a statement; `SQLExecDirect(stmt, case.sql, SQL_NTS)`. Accept
      `SQL_SUCCESS` or `SQL_SUCCESS_WITH_INFO`; otherwise fail the case with
      the SQLSTATE/message.
   3. Derive the column count from the expected rows
      (`case.expected.first().len()`); `SQLNumResultCols`/`SQLDescribeCol` are
      not implemented and must not be used.
   4. Fetch loop: call `SQLFetch(stmt)` until `SQL_NO_DATA`. For each
      `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`, read every column
      `1..=columns` with `driver.get_data(stmt, column, SQL_C_CHAR, 256)`.
      For a column, loop while the return is `SQL_SUCCESS_WITH_INFO` after a
      `01004`/truncated part, concatenating `text`; stop at `SQL_SUCCESS`.
      `SQL_NULL_DATA` (`text` is `None`) fails the case (“unexpected NULL
      cell”); any other return fails with the SQLSTATE/message. A value longer
      than the buffer is therefore assembled across calls.
   5. Accumulate the text rows across all pages. If more than
      `case.expected.len()` rows arrive, fail immediately
      (“returned more rows than expected”) so a broken `has_more` cannot loop
      forever.
   6. Compare with `queries::compare_rows(&actual, &case.expected, true)` and
      report `PASS <case>` or `FAIL <case>: <error>`.
   7. Free the statement, disconnect, and free the DBC and environment.
3. Print `<n> passed, <m> failed` per sidecar; the process exits non-zero if
   any sidecar/case failed.

The tier is read-only against `test-harness/data`; it never rewrites the
expected files. It does not touch `REQUIRED_SCENARIOS`, `PENDING_REPLAY`, or the
golden-set pin.

## Sample commands and wiring

Library mode (linked SDK) and DLL mode both run the same tier:

```powershell
# Rust sample (built with cargo build -p flex-odbc-rust-sample)
cargo run -p flex-odbc-test-harness -- --library --queries `
  --sidecar "`"target\debug\rust-sidecar.exe`""
cargo run -p flex-odbc-test-harness -- --dll target\release\flex_odbc.dll --queries `
  --sidecar "`"target\debug\rust-sidecar.exe`""

# All three samples via the configured commands
$env:FLEX_ODBC_CONFORMANCE_SIDECARS = @(
  "$PWD\target\debug\rust-sidecar.exe",
  "dotnet `"$PWD\samples\csharp-sample\src\bin\Release\net10.0\CSharpSidecar.dll`"",
  "java -jar `"$PWD\samples\java-sample\target\java-sidecar.jar`""
) -join "`n"
cargo run -p flex-odbc-test-harness -- --library --queries
cargo run -p flex-odbc-test-harness -- --dll target\release\flex_odbc.dll --queries
```

`scripts/test.ps1` and CI:

- `scripts/test.ps1` adds the two `--queries` invocations after the existing
  lifecycle runs, using the built Rust sample and the release DLL.
- The CI `sample-conformance` job adds `--queries` to the two existing
  `cargo run -p flex-odbc-test-harness` invocations; the configured sidecar
  list already contains Rust, C#, and Java. The harness supplies
  `FLEX_ODBC_SAMPLE_DATA`, so no new CI environment variable is needed.
- The samples are built before the tier runs (as today). The harness must not
  link or launch the SQL Server driver.

## Failure cases

- **Missing data directory / env var / file**: the sidecar fails at startup
  with a stderr message naming the variable or file; the harness reports that
  sidecar command as failed. Protocol stdout stays clean.
- **Malformed CSV** (wrong header, wrong field count, unparsable value): same
  startup failure with `file:line`.
- **Unknown query**: `SQLExecDirect` returns `SQL_ERROR` / `HY000` “unknown
  query”. The tier never sends one; sample unit tests cover it.
- **Row or column mismatch**: `compare_rows` returns an error such as
  `row 2, column 1: expected "Carol", got "carol"` or
  `row 3: expected 7 columns, got 6`; the tier prints it with the case name and
  exits non-zero. A row-count mismatch (`expected N, got M`) covers both short
  and long results.
- **NULL cell**: the fixtures contain no NULLs; a `SQL_NULL_DATA` result fails
  the case with an explicit “unexpected NULL cell” message. `compare_page`
  likewise refuses null cells because the expected CSVs have no null
  representation.
- **Page-boundary bug**: an always-`false` `has_more` still yields the correct
  rows (one page) and passes the tier; the page split is asserted by sample
  unit tests, not by the ODBC-level tier. An always-`true` `has_more` is caught
  by the extra-row guard or, if the sidecar stops returning rows, by the row
  count check.
- **Sidecar hang**: there is no request deadline yet (#1, ADR 0002); a hung
  sidecar blocks the tier. Recorded as a known limitation, not a test.

## Not covered

- `SQLBindCol`: the tier uses `SQLGetData` for every column; binding and mixed
  bound/unbound columns remain deferred.
- Wide (`SQL...W`) entrypoints and non-`SQL_C_CHAR` target types.
- Metadata assertions (`SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`,
  `SQLRowCount`): Phase 1; the tier derives the column count from the expected
  rows and does not compare type/size/nullability.
- NULL results and fixture rows containing commas or quoting (the CSV format
  has neither).
- Parameters, filtering, arbitrary SQL, and updates: unknown SQL is `HY000`.
- The C# `OdbcBackend` (real SQL Server access) is not exercised by the tier;
  it remains a manual/real-DB backend. Rust and Java have no real-DB backend.
- Streaming, prefetch, timeouts, and cancellation (pull/unary; #1, ADR 0002).
- Function-baseline assertions are a separate tier: the mock sidecar remains
  the function-replay oracle, and the `--queries` tier does not assert function
  baselines. The CSV samples are additionally verified by `--replay` (27
  passed, 27 pending, 0 failed) because the backend also answers the
  function-replay SQL shapes listed above.

## Deferred items resolved / new gaps

Resolved by this work (mark the existing entry `resolved` in the implementing
PR):

- `docs/deferred.md` “2026-12-01 — Query tier and CSV backend are the next
  Phase 2 work — open”: the query tier drives `query_cases()`/`compare_rows`
  against the samples, and the samples read the fixture CSVs.

Not resolved:

- C# `OdbcBackend` still consumes a lookahead row and uses placeholder
  metadata; this tier does not exercise it.
- Metadata (`SQLNumResultCols`/`SQLDescribeCol`), `SQLBindCol`, wide
  entrypoints, and typed/NULL cells remain separate work.
- Timeouts and cancellation (#1, ADR 0002).

New gaps and decisions this spec introduces:

- The column count is derived from the expected CSVs until `SQLNumResultCols`
  lands; the tier will keep working when metadata is implemented, but it does
  not validate it.
- The page split (2 rows, `has_more`) is proven only by sample unit tests; the
  ODBC-level tier observes the merged rows. A future harness hook could count
  fetch requests, but that is out of scope.
- The CSV parser is duplicated in three languages (Rust, C#, Java); there is
  no shared implementation, so the three must be kept behaviorally identical.
- `queries.rs`’s module comment says “the samples and sidecars must not read
  the fixtures directly.” This feature supersedes that for the **source**
  files: samples read `customers.csv`/`orders.csv` from
  `FLEX_ODBC_SAMPLE_DATA`, while `expected/*.csv` stay harness-only. Update the
  comment when implementing.
- The CSV backend must keep answering the function-replay SQL shapes in
  addition to the three query cases, so `--replay` stays green against the
  samples (27 passed, 27 pending, 0 failed). The mock remains the
  function-replay oracle; the sample replay is an additional
  cross-implementation check, not a replacement. Adding a function scenario
  whose SQL the CSV backend does not recognize would make the sample replay
  fail with `HY000`, so extend the sample match list with the scenario.

## Conflicts / pending

- No reference-vs-capture conflict: the expected CSVs are the SQL Server
  baselines and are treated as the oracle; no new capture is required.
- No function-fixture change: the golden set stays 27 and
  `REQUIRED_SCENARIOS` is untouched.
- Pending dependencies: `SQLNumResultCols` (column count is derived instead),
  `SQLBindCol` (not used), and #1/ADR 0002 (no timeout/cancel). The tier
  requires `SQLExecDirect`, `SQLFetch`, `SQLGetData`, `SQLDriverConnect`, and
  handle allocation/free, all of which are implemented on this branch.
