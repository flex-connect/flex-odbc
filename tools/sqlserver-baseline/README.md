# SQL Server baseline capture

A .NET console app that owns the SQL Server side of the test baselines:

- creates `flex_odbc_test` and loads `test-data/customers.csv` and
  `orders.csv`,
- rewrites the query result CSVs and `query-baselines.json` from SQL Server,
- captures function-level ODBC responses into `function-baselines.json`.

Everything is generated from the installed SQL Server ODBC driver; nothing is
hand-written.

## Build

```powershell
dotnet build tools\sqlserver-baseline\SqlServerBaseline.csproj -c Release --nologo
```

CI does not build or run the tool: GitHub's Windows runners have no SQL Server,
and no workflow builds `SqlServerBaseline.csproj`. The checked-in CSVs and JSON
are the CI baselines.

## Commands

Prerequisites, the four commands (`load`, `queries`, `functions`, `all`), and
container setup are in
[BUILD.md](../../BUILD.md#capturing-sql-server-baselines). The JSON is the
machine oracle; the CSVs are human-readable views. A `wchar` `# execAs:`
executes the SQL through `SQLExecDirectW` (UTF-16LE), so an N-prefixed literal
can carry a character the active code page cannot encode.

Tool-specific options:

- `--case` requires `--queries-out` and refuses the checked-in JSON path; the
  single-case CSV view is written beside the scratch JSON, not into the
  checked-in expected directory.
- `--isolate <name>` (repeatable) captures a function scenario in its own
  process; needed only for a scenario that crashes the legacy driver in a
  long-lived process (`copy_desc_stale_source`, `copy_desc_stale_target`).
- `--capture <name>` (repeatable) captures only that scenario and merges it
  into the baseline at `--out` (default the checked-in path), keeping every
  other record; `--capture-phase <n>` (repeatable) does the same for every
  scenario in phase `n`.
- `--scenario <name>` captures one scenario while iterating; see step 4 of
  [.claude/skills/odbc-test-author/SKILL.md](../../.claude/skills/odbc-test-author/SKILL.md#steps).

The SA password is read from `MSSQL_SA_PASSWORD`, `FLEX_ODBC_BASELINE_PASSWORD`,
or the container's environment. It is never accepted on the command line and
never written to the output.

## Source data

`test-data/customers.csv` and `test-data/orders.csv` are loaded into
`dbo.customers` and `dbo.orders`:

| `dbo.customers` | Type | `dbo.orders` | Type |
|---|---|---|---|
| `customer_id` | `INT` PK | `order_id` | `INT` PK |
| `name` | `NVARCHAR(64)` | `customer_id` | `INT` FK |
| `country` | `VARCHAR(2)` | `revenue` | `DECIMAL(10,2)` |
| `created_at` | `DATETIME` | `order_ts` | `DATETIME` |
| `credit_limit` | `DECIMAL(10,2)` | `discount_rate` | `FLOAT` |
| `active` | `BIT` | `quantity` | `INT` |
| `rating` | `FLOAT` | `paid` | `BIT` |

Per-case detail is in
[docs/test-specs/phase-0/query-fixture-cases.md](../../docs/test-specs/phase-0/query-fixture-cases.md).

## Add a query case

The workflow is in
[.claude/skills/odbc-test-author/SKILL.md](../../.claude/skills/odbc-test-author/SKILL.md#query-cases).

Running `queries` fills in the header and rows from SQL Server; review the
generated file and commit it. Cells are the driver's `SQLGetData` text
(`SQL_C_CHAR`, or `SQL_C_WCHAR` for a `readAs: wchar` case), not a .NET
reformat: timestamps are `YYYY-MM-DD HH:MM:SS[.fff]` (SQL Server `DATETIME`
wall-clock, space, no `Z`), booleans are `"0"`/`"1"`, decimals keep two places,
and doubles are the driver's text form (for example `3.7999999999999998`,
`5.0000000000000003E-2`).

## Scenario catalog

`Scenarios/<Domain>Scenarios.cs` is the only hand-authored expectation source.
Each scenario declares its name, phase, replay policy (`flex` or
`capture-only`), portability (`portable`, `dm`, or `server`), and an ordered
sequence of calls. Each call records the ODBC response and the fields to assert
later (`match`). `Catalog.cs` concatenates the 25 domain lists in the order the
checked-in JSON uses.

Add a scenario to the matching domain file, then run `functions`. The tester
workflow (required-scenario list, replay classification, capture loop) is in
[.claude/skills/odbc-test-author/SKILL.md](../../.claude/skills/odbc-test-author/SKILL.md);
the `task-tester` agent follows it.

## Output schema

`function-baselines.json` (`schemaVersion: 1`):

```json
{
  "schemaVersion": 1,
  "capturedWith": { "tool": "sqlserver-baseline/1", "driver": "SQL Server",
    "driverVersion": "...", "dbmsVersion": "..." },
  "scenarios": [
    {
      "name": "execute_before_prepare",
      "phase": 0,
      "replay": "flex",
      "portability": "portable",
      "steps": [
        { "id": "execute", "call": "SQLExecute", "args": { "handle": "stmt" },
          "return": "SQL_ERROR", "returnCode": -1, "sqlState": "HY010",
          "origin": "driver", "match": ["return", "sql_state"] }
      ]
    }
  ]
}
```

A step may also carry `nativeError`, `message`, `diagnostics`, and `result`
(scalar or metadata values such as a column count or `SQLDescribeCol` output).
`match` names the fields the harness asserts; everything else is reference
material, because SQL Server message text and native errors are not portable.
Step `args` record what a replay needs to rebuild the call: handle names
(`env`/`dbc`/`stmt`), numeric arguments (attribute, value, record), and
argument kinds rather than content (`input: default|empty|given` and
`outputLength` for connect steps — the connection string itself is never
recorded, it carries credentials).

`test-harness/src/function_baselines.rs` validates the schema, required
scenario names, return symbols, SQLSTATE shape, and that it contains no
credentials.

`query-baselines.json` (`schemaVersion: 2`), the machine oracle the harness
reads:

```json
{
  "schemaVersion": 2,
  "capturedWith": { "tool": "sqlserver-baseline/2", "driver": "..." },
  "cases": [
    {
      "name": "country_revenue",
      "sql": "select c.country, sum(o.revenue) as revenue ...",
      "ordered": true,
      "columns": [
        { "name": "revenue", "typeCode": 3, "columnSize": 38,
          "decimalDigits": 2, "nullable": true }
      ],
      "rows": [["300.00"]]
    }
  ]
}
```

- Every column object carries the `SQLDescribeCol` fields the harness asserts:
  `name`, `typeCode`, `columnSize`, `decimalDigits`, and `nullable`
  (`SQL_NO_NULLS`/`SQL_NULLABLE` as a boolean).
- `readAs` (`"char"` or `"wchar"`) is copied from the case's optional
  `# readAs:` line and omitted when unauthored; the loader defaults to `char`.
  A `wchar` case is captured with `SQLGetData(SQL_C_WCHAR)` and decoded as
  UTF-16LE.
- `execAs` (`"char"` or `"wchar"`) is copied from the case's optional
  `# execAs:` line and omitted when unauthored; the loader defaults to `char`.
  A `wchar` case executes the SQL with `SQLExecDirectW` (UTF-16LE), which the
  replay path mirrors with its own `execAs`. `execAs` is independent of
  `readAs`: a case may execute wide and still read `SQL_C_CHAR`.
- A JSON `null` cell is `SQL_NULL_DATA`; the CSV view renders it as the
  `NULL` token so it cannot be read as text. Rows use the same canonical text
  as before for non-NULL cells.
- `ordered` is always `true`: the SQL text fixes the order.
- Both artifacts come from one capture; the `# name:` / `# query:` /
  `# readAs:` / `# execAs:` lines are preserved verbatim and the rows below the
  header are generated. Never hand-edit `query-baselines.json` or the CSV rows.

## Design

- Query capture calls `odbc32.dll` directly (the Windows Driver Manager), like
  function capture; loading uses `System.Data.Odbc`.
- Function capture calls `odbc32.dll` directly (the Windows Driver Manager), so
  it records per-call return codes, SQLSTATEs, diagnostics, and handle state.
- Driver detection reads the ODBC driver registry, preferring `ODBC Driver 18`,
  then `17`, then the legacy `SQL Server` driver.
- Container management shells out to `docker`; the password is passed through
  the child environment, not argv.
- Output is deterministic (catalog order, indented JSON, no timestamps, LF line
  endings, atomic temp-file move). `app.manifest` sets the active code page to
  UTF-8 (65001), recorded as `activeCodePage: 65001`; a `--capture` merge
  refreshes `capturedWith` from the current run and leaves every other scenario
  record unchanged.
