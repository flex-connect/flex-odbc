# flex-odbc test harness

A reusable conformance harness for flex-odbc sidecar implementations. It drives
the SDK (the linked library or a built `flex_odbc.dll`) through the implemented
ODBC lifecycle against any sidecar command line. The contract the server must
implement is in
[docs/developer/sidecar-guide.md](../docs/developer/sidecar-guide.md).

```
cargo run -p flex-odbc-test-harness -- [--library | --dll <path>] [--case <name>]... [--scenario <name>]... [--strict-acceptance] [--baseline-dir <dir>] [--setup-sql <file>] [--sidecar-env KEY=VALUE]... [--sidecar <command>]...
```

Connection strings are configurable per tier for real-driver runs:

- `--connection-string <string>` — base connection string for every tier.
- `--lifecycle-connection-string <string>`, `--replay-connection-string <string>`,
  `--queries-connection-string <string>`, `--parameters-connection-string <string>`
  — per-tier overrides. The query, parameter, and replay flags require their
  tier (the unified run or the matching tier alias).
- `--dsn-key KEY=VALUE` — repeatable; adds or replaces a key in the base
  connection string (ASCII case-insensitive key, later duplicates win). The
  value is never echoed in errors.
- `--user-dsn <name>` — installs a per-user DSN named `<name>` under an
  isolated `FLEX_ODBC_ODBCINI_ROOT` root, seeded from the base connection
  string after `--dsn-key` (excluding `DSN`/`DRIVER`; `Driver` is the base's
  non-empty `DRIVER`, else `flex-odbc`), and uses `DSN=<name>;` as the base.
  The name follows the host's DSN-name rules.
- Environment variables `FLEX_ODBC_HARNESS_CONNECTION_STRING` and
  `FLEX_ODBC_HARNESS_LIFECYCLE_CONNECTION_STRING`,
  `FLEX_ODBC_HARNESS_REPLAY_CONNECTION_STRING`,
  `FLEX_ODBC_HARNESS_QUERIES_CONNECTION_STRING`, and
  `FLEX_ODBC_HARNESS_PARAMETERS_CONNECTION_STRING` supply the same inputs; an
  empty value counts as unset.

Precedence per tier: tier CLI flag, tier environment variable, base CLI
`--connection-string`, base environment variable, tier default
(`DSN=mock;UID=user;PWD=secret;` for lifecycle, `DSN=replay;` for replay,
`DSN=queries;` for queries, `DSN=parameters;` for parameters). Connection-string
flags are rejected with `--dm`; environment values are ignored. Connection
values and credentials are never printed.

The lifecycle body runs mock-shaped assertions (exact connection-string echo,
redacted report line, non-ASCII DSN, truncated echo, `SQLDescribeParam` shape,
`SQLConnect` success) only for the in-process CSV path, the mock in library
`run_commands`, or a `--sidecar` whose executable stem is
`flex-odbc-mock-sidecar` (case-insensitive, optional `.exe`). Every other
sidecar runs real-driver mode: connect and `SQLConnect` accept
`SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`, a completed connection string must be
non-empty, and the `SQLConnect` step is skipped when the configured lifecycle
string has no `DSN`. Host-owned checks (`08002`, `HY010`, `08003`, `08001`,
`IM002`) stay unconditional.

### Authentication keys

There are no `--auth` flags: authentication is expressed in the connection
string, which is passed verbatim to `SQLDriverConnect`; credential keys ride
verbatim and are never logged.

| Family | Connection-string keys | Required sidecar capability |
| --- | --- | --- |
| Basic | `UID` + `PWD` | `supports_auth_material` |
| UID-only | `UID` | none |
| Anonymous | none | none |
| Bearer | `AccessToken` | `supports_auth_material` |
| API key | `ApiKey`, optional `ApiKeyName` | `supports_auth_material` |
| OAuth2 | `OAuth2AccessToken`, `OAuth2RefreshToken`, `OAuth2ClientSecret` | `supports_auth_material`; `OAuth2RefreshToken` stays host-side only; refresh requires `supports_auth_refresh` on both peers; provider configuration is sidecar-owned via `supports_auth_config`/`auth_config` |
| Integrated | `Trusted_Connection` or `Integrated Security` truthy | `supports_auth_material` + `supports_integrated_auth` |
| Certificate | `CertificateStore`, `CertificateThumbprint`, `CertificateFile`, `CertificateKeyFile`, `CertificatePassword` | `supports_auth_material` + `supports_certificate_auth` |

Removed keys are `IM001`: `ApiKeyFile`, `ApiKeyEnv`, `ApiKeyLocation`,
`BearerToken`, `BearerTokenFile`, `BearerTokenEnv`, `OAuth2AccessTokenFile`,
`OAuth2AccessTokenEnv`, `OAuth2RefreshTokenFile`, `OAuth2RefreshTokenEnv`,
`OAuth2CaFile`, `OAuth2CaCert`. Sidecar-owned OAuth2 provider keys are also
`IM001`: `OAuth2Preset`, `OAuth2Flow`, `OAuth2ClientId`, `OAuth2ClientAuth`,
`OAuth2DiscoveryUrl`, `OAuth2Issuer`, `OAuth2AuthorizationEndpoint`,
`OAuth2TokenEndpoint`, `OAuth2DeviceAuthorizationEndpoint`, `OAuth2Scope`,
`OAuth2RedirectUri`, `OAuth2HttpTimeoutMs`, `OAuth2InteractiveTimeoutMs`.

With no tier flag the run is unified: one invocation runs the lifecycle (step
0) and then every tier, in order — the captured function-baseline replay, the
query tier, and the parameter tier.

- `--library` — drive the SDK library linked into the harness.
- `--dll <path>` — load a built driver DLL. Without either flag, the harness
  loads the newest built DLL under `target` (release or debug), else
  `--library`.
- `--sidecar <command>` — repeat for multiple implementations. If omitted, the
  harness reads newline-separated command lines from
  `FLEX_ODBC_CONFORMANCE_SIDECARS`.
- `--case <name>` — repeat to run only the named query cases, in fixture order;
  every name must match exactly. Valid only for a query-bearing run (the
  unified form or the deprecated query alias).
- `--scenario <name>` — repeat to run only the named function-baseline
  scenarios, in fixture order; every name must match exactly. Valid only for a
  replay-bearing run (the unified form or the deprecated replay alias). An
  unmatched name fails before any server starts.
- `--allow-unsupported` — skip a function-baseline scenario whose first failing
  step is a function the sidecar declared unimplemented in its hello reply and
  that returned `HYC00`/`IM001`. Legal only for a starter sidecar and only for
  a replay-bearing run.
- `--strict-acceptance` — unified run only, with an explicit `--sidecar`: assert
  the derived acceptance counts (lifecycle passed; replay passed and pending
  equal to the loaded coverage with zero failures and skips; every query and
  parameter case passed). Rejected with a tier alias, `--case`, `--scenario`,
  `--allow-unsupported`, or `--dm`.

### Driver options

- `--baseline-dir <dir>` / `FLEX_ODBC_HARNESS_BASELINE_DIR` — load
  `query-baselines.json`, `parameter-baselines.json`, and
  `function-baselines.json` from `<dir>` instead of `test-data/expected/`.
  Every harness baseline load uses the override: the query tier, the parameter
  tier, the function replay, and the `--dm` query coverage. Sample data
  (`customers.csv`, `orders.csv`, `FLEX_ODBC_SAMPLE_DATA`) is not overridden;
  it stays in the resolved `data_dir()`. The environment variable's empty value
  counts as unset and the CLI flag wins over it. Validation runs before any
  server starts: `<dir>` must exist and be a directory, and each selected
  tier's file must exist, be readable, and parse/validate with the existing
  loader (`--case`/`--scenario` selection and `--strict-acceptance` counts use
  the overridden documents). Unselected tier files are not required, so a
  partial override directory works for a subset run. Errors name
  `--baseline-dir` and the offending path. The harness never writes to the
  override directory or the checked-in baselines.
- `--setup-sql <file>` — optional data-seeding statements executed once per
  driver/server iteration (once in `run_cli`, once per `--sidecar` command)
  after the lifecycle and replay tiers and immediately before the query tier
  (or before the parameter tier when the query tier is not selected). Rejected
  unless the run is query- or parameter-bearing, and rejected with `--dm`. The
  file must exist, be readable, and contain at least one statement; missing,
  unreadable, empty, and comment-only files are usage errors naming
  `--setup-sql`. Statements split on top-level `;` outside single-quoted
  literals (`''` escapes a quote), double-quoted identifiers (`""` escapes a
  quote), `--` line comments, and `/* ... */` block comments; `[` and `]` are
  ordinary text, so a `;` inside `[...]` splits; comments inside a statement
  stay verbatim, empty or comment-only segments are skipped, and an
  unterminated construct swallows the rest of the text. Execution connects with the resolved queries connection string
  (`selection.connections.queries`, including `--queries-connection-string`,
  base, environment, and `--user-dsn`), runs each statement with ANSI
  `SQLExecDirect` and `SQL_NTS` (accepting `SQL_SUCCESS`,
  `SQL_SUCCESS_WITH_INFO`, and `SQL_NO_DATA`), closes the cursor with
  `SQLFreeStmt(SQL_CLOSE)`, frees the statement, and disconnects and frees
  handles at the end. Output is `SUMMARY tier=setup passed=<n> failed=0` on
  success. A statement failure prints `FAIL  setup statement <1-based index>`
  with the driver diagnostics, `SUMMARY tier=setup passed=<n> failed=1`, skips
  the query/parameter tiers, and exits non-zero; a connect failure prints
  `FAIL  setup connect` with the DBC diagnostics and `SUMMARY tier=setup
  passed=0 failed=1`. Without `--setup-sql` there is no setup connection and no
  `SUMMARY tier=setup` line.
- `--sidecar-env KEY=VALUE` — repeatable; adds an environment variable to every
  child process spawned from `--sidecar`, overriding inherited values (the
  rest of the environment, including `FLEX_ODBC_SAMPLE_DATA`, still reaches
  the child). Split at the first `=`: the value may be empty or contain `=`. A
  pair without `=` or with an empty key is a usage error naming
  `--sidecar-env` and `KEY=VALUE`; the error never echoes the value or the
  malformed argument. Duplicate keys match ASCII case-insensitively, are
  applied in argument order, and a later duplicate wins with its last spelling.
  Rejected with `--dm`, and rejected when no explicit `--sidecar` flag is
  present (including the in-process CSV path and commands supplied only through
  `FLEX_ODBC_CONFORMANCE_SIDECARS`). The harness's own process environment is
  not modified, and values are never printed or logged in errors, usage,
  `--help`, or run output.

The deprecated single-tier aliases (`--replay`, `--queries`, `--parameters`)
are hidden from `--help` but still accepted; each selects exactly its own tier
and they may combine. The unified form replaces them.

The tiers are:
- function replay — the captured function-baseline scenarios (see below).
- query tier — execute → fetch → `SQLGetData`, compared with
  `test-data/expected/query-baselines.json`.
- parameter tier — bind each `test-data/expected/parameter-baselines.json`
  case's parameters with `SQLBindParameter`, execute, fetch, and compare the
  rows with `query_baselines::compare_rows`.

Each tier that runs prints exactly one stable line for scripts and CI, in
addition to the human `PASS`/`FAIL`/`PEND` output:

```text
SUMMARY tier=lifecycle passed=<n> failed=<n>
SUMMARY tier=replay passed=<n> failed=<n> pending=<n> skipped=<n>
SUMMARY tier=setup passed=<n> failed=<n>
SUMMARY tier=queries passed=<n> failed=<n>
SUMMARY tier=parameters passed=<n> failed=<n>
```

`skipped` is `0` when no skip is in effect.

The harness resolves its fixture directory at runtime, in this order:

1. `FLEX_ODBC_TEST_DATA` when set and non-empty, used unconditionally (no
   existence check and no fallback; an empty value is treated as unset);
2. `test-data/` beside the running executable, when it is a directory;
3. `test-data/` one level above the running executable, when it is a directory;
4. `test-data/` next to the crate manifest directory (the in-repo fallback).

The resolved directory supplies the query, function, and parameter baselines
and the source CSVs. The harness sets `FLEX_ODBC_SAMPLE_DATA` to that same
resolved directory for every sidecar it spawns and for the in-process CSV
server, so the CSV-backed samples read the source fixtures without manual
environment setup. `target_dir()` is dev-only and unaffected by
`FLEX_ODBC_TEST_DATA` or the executable location.

The command is a full gRPC server command line, so quoted paths and runtimes
work:

```
cargo run -p flex-odbc-test-harness -- --dll target\release\flex_odbc.dll `
  --sidecar "dotnet samples\csharp-sample\src\bin\Debug\net10.0\CSharpSidecar.dll" `
  --sidecar "java -jar samples\java-sample\target\java-sidecar.jar"
```

For each command the harness allocates an environment and two connections,
checks the connect/reconnect/disconnect SQLSTATEs, truncation and non-ASCII
handling, `SQLConnect`, free-with-live-children, and that the sidecar exits when
the environment is freed. It reports `PASS`/`FAIL` per sidecar and exits non-zero
if any fail.

## Package layout

`src/` is the reusable harness: the `DriverApi`/`SidecarConfig` library, the
`flex-odbc-test-harness` CLI, and the mock sidecar binary. `tests/` is the SDK
conformance suite (Cargo integration tests) that consumes the harness against
the mock. Baseline handling is split the same way in both suites:
`function_baselines.rs`/`query_baselines.rs`/`parameter_baselines.rs` load,
validate, and compare the fixtures, while
`function_baseline_replay.rs`/`query_baseline_replay.rs`/
`parameter_baseline_replay.rs` execute them. The parameter runner reuses the
query tier's fetch loop and row comparison.

## Library use

```rust
use flex_odbc_test_harness::{DriverMode, run_commands};

let results = run_commands(
    &DriverMode::Dll("target/release/flex_odbc.dll".into()),
    &["path/to/sidecar.exe".to_owned()],
);
```

`SidecarConfig` and the lifecycle helpers are public for repository tests; the
`flex-odbc-test-harness` binary is the user-facing entry point.

The harness drives the implemented statement surface through `--replay`
(`SQLExecDirect`, `SQLFreeStmt`, `SQLCloseCursor`, `SQLFetch`, `SQLBindCol`,
`SQLGetData`, `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`, and
`SQLRowCount`); the fixed lifecycle scenario remains connection-level.

## Result fixtures

`test-data/customers.csv` and `test-data/orders.csv` are the source data the
CSV-backed samples load from `FLEX_ODBC_SAMPLE_DATA`. The SQL Server capture is the oracle:

- `test-data/expected/query-baselines.json` — the machine-readable cases at
  `schemaVersion: 2`. The JSON keys are `name`, `sql`, `ordered`, optional
  `readAs` (`char`/`wchar`), `columns`, and `rows`. Every column is an object
  with `name`, `typeCode`, `columnSize`, `decimalDigits`, and `nullable`; every
  cell is a string or JSON `null` (a `SQL_NULL_DATA` cell).
  `query_baselines::query_cases()` surfaces `rows` as `QueryCase::expected`;
  the loader still accepts `schemaVersion: 1` text columns;
- `test-data/expected/*.csv` — generated human-readable views of the same rows;
  a `NULL` token marks a NULL cell. The `# name:`, `# query:`, and
  `# readAs:` lines are the only authoring input.

`test-data/expected/parameter-baselines.json` is a separate, hand-authored,
schema-version-1 fixture for `--parameters`; it is not a SQL Server capture.
Each case has `name`, `sql`, `ordered`, `parameters`, `columns`, and `rows`. A
parameter has `number` (1-based), `valueType` (the ODBC C type, for example
`SQL_C_CHAR` 1), `parameterType` (the ODBC SQL type, for example `SQL_INTEGER`
4), `columnSize`, `decimalDigits`, and a typed `value` such as
`{ "text": "3" }`. The runner encodes `text` in the active code page (UTF-16LE
for `SQL_C_WCHAR`) plus a NUL, sets the indicator to the byte length without
the NUL, and includes the NUL in `BufferLength`. The two cases bind `"3"` and
`"6"` into the one parameterized shape the mock special-cases and every CSV
sample substitutes (`select name from customers where customer_id = ?`), so a
reused or cached binding shows up as a `Carol` answer for the `"6"` case.

The test layers read the JSON; they never parse CSV. The mock sidecar
hard-codes rows mirroring these cases, and `test-harness/tests/query_baseline_replay.rs`
fails if the two drift. Each expected CSV starts with
`# name: <case>` and `# query: <the SQL this case runs>` metadata (plus an
optional `# readAs:` line), followed by a CSV header and the captured rows. The
query lives in the data, not in code.

### `customers.csv`

| column | type | notes |
|---|---|---|
| `customer_id` | integer | primary key |
| `name` | string | |
| `country` | string | ISO country code |
| `created_at` | timestamp | ISO-8601 UTC, `YYYY-MM-DDTHH:MM:SSZ` |
| `credit_limit` | double | |
| `active` | boolean | `true` / `false` |
| `rating` | double | 0–5 |

### `orders.csv`

| column | type | notes |
|---|---|---|
| `order_id` | integer | primary key |
| `customer_id` | integer | joins `customers.customer_id` |
| `revenue` | decimal | summed as exact integer cents internally |
| `order_ts` | timestamp | ISO-8601 UTC, `YYYY-MM-DDTHH:MM:SSZ` |
| `discount_rate` | double | 0–1 |
| `quantity` | integer | |
| `paid` | boolean | `true` / `false` |

### Expected cases

- `expected/country-revenue.csv` — join + group by country:

  ```sql
  select c.country, sum(o.revenue) as revenue
  from customers c
  join orders o on c.customer_id = o.customer_id
  group by c.country
  order by c.country
  ```

- `expected/customer_lookup_by_id.csv` — one customer name looked up through a
  `<customer_id> = ?` filter, with the case's single input binding.
- `expected/customers.csv` — every typed customer column, ordered by
  `customer_id`.
- `expected/orders.csv` — every typed order column, ordered by `order_id`.
- `expected/scalar_edge_values.csv` — one literal row covering NULL, min, max,
  zero, empty text, and the integer/text/decimal/float/bit/timestamp families.
- `expected/wide_text.csv` — a 300-byte value (the 256-byte part read) and an
  accented value read as `SQL_C_CHAR`; `# execAs: wchar` runs the text through
  `SQLExecDirectW` so the N-prefixed literal survives the active code page.
- `expected/longvarchar_20kb.csv` — one 20,000-byte `SQL_LONGVARCHAR` row
  (type code -1, column size 2147483647) read from the `longvarchar_fixture`
  table, read as `SQL_C_CHAR`; forces `01004` part reads across the 256-byte
  buffer.
- `expected/unicode_wchar.csv` — `# readAs: wchar` and `# execAs: wchar`:
  accented and emoji text executed wide and read as `SQL_C_WCHAR`.
- `expected/many_rows.csv` — 147 ordered rows from a three-way cross join,
  within one 500-row page.
- `expected/empty_result.csv` — a real three-column schema with zero rows.

`query_cases()` returns all ten cases (`country_revenue`,
`customer_lookup_by_id`, `customer_types`, `order_types`, `scalar_edge_values`,
`wide_text`, `longvarchar_20kb`, `unicode_wchar`, `many_rows`, `empty_result`;
the names come from each file's `# name:` line). The mock and the host tier with
the mock run the full ten-case matrix, as does the Java sample; the reduced Rust
and C# starters (ADR 0015) implement `customer_types` and `longvarchar_20kb`,
and their CI waves run the query tier for those cases.

### SQL Server baselines

The expected JSON and CSV views are generated from SQL Server through its ODBC
driver, not hand-written. `tools/sqlserver-baseline` is a console app with four
commands: `load` recreates the `flex_odbc_test` schema from the source CSVs and
loads the rows; `queries` rewrites `test-data/expected/*.csv` and
`test-data/expected/query-baselines.json` from each `# name:`/`# query:` pair;
`functions` writes `test-data/expected/function-baselines.json`; `all` does both
captures after one load.

Prerequisites: Docker, a SQL Server ODBC driver (`ODBC Driver 18`, `17`, or the
legacy `SQL Server` driver; the tool prefers them in that order), and .NET SDK
10.

```powershell
# Use an existing running container; read the SA password from its environment.
dotnet run --project tools\sqlserver-baseline -c Release -- queries

# Or create/start a container (set the password once).
$env:MSSQL_SA_PASSWORD = "<strong password>"
dotnet run --project tools\sqlserver-baseline -c Release -- all --start-container
```

The default database is `flex_odbc_test`; `--server`, `--database`, and
`--driver` override the connection. `--container` selects the Docker container
used to find the SA password (and to start it, with `--start-container`); the
container listens on `localhost,1433`. `queries` and `functions` load first;
pass `--no-load` to reuse existing data.

To add a query case, create `test-data/expected/<case>.csv` with the metadata lines:

```
# name: <case>
# query: select ... from ...
```

then run:

```powershell
dotnet run --project tools\sqlserver-baseline -c Release -- queries
```

It fills in the header and rows from SQL Server; review
the generated file and commit it. Timestamps are stored as UTC wall-clock
values (SQL Server `DATETIME` columns, so both modern and legacy drivers return
them consistently) and written back as `YYYY-MM-DDTHH:MM:SSZ`; decimals keep
two places, doubles use a minimal decimal form, and booleans are `true`/`false`.

This is a local development step, not part of CI: GitHub's Windows runners do
not provide Docker. The checked-in files are the baselines CI uses.

### Function-level baselines

The same tool calls the Windows Driver Manager and records the ODBC-visible
outcome of each step in a scenario catalog: return code, SQLSTATE, native
error, message, diagnostic records, and returned values. The catalog lives in
`tools/sqlserver-baseline/Scenarios/<Domain>Scenarios.cs`, and `Catalog.cs`
fixes the order; `functions` writes `test-data/expected/function-baselines.json`.

```powershell
dotnet run --project tools\sqlserver-baseline -c Release -- functions

# Iterate on one scenario without touching the checked-in file:
dotnet run --project tools\sqlserver-baseline -c Release -- functions `
  --no-load --scenario execute_before_prepare --out "$env:TEMP\one.json"
```

The checked-in JSON is the CI baseline. `test-harness/src/function_baselines.rs`
validates its schema, required scenario names, return symbols, SQLSTATE shape,
and that it contains no credentials. Each step records which fields are
asserted (`match`): return codes and portable SQLSTATEs are the contract;
SQL Server message text and native errors are reference only. Never hand-edit
the generated JSON — change the catalog and re-capture.

Step `args` record what a replay needs to rebuild the call: handle names
(`env`/`dbc`/`stmt`), numeric arguments (attribute, value, record), and
argument kinds rather than content (`input: default|empty|given` and
`outputLength` for connect steps — the connection string itself is never
recorded, it carries credentials).

### Replay

`test-harness/src/function_baseline_replay.rs` turns captured scenarios back into the same calls
against the driver and asserts them with the baseline matcher:

- **Policy:** only `replay == "flex" && portability == "portable"` scenarios
  run. `dm` captures are reference-only (the Driver Manager screens those
  calls before the driver), and `capture-only` scenarios assert server
  behavior.
- **Pending:** a flex/portable scenario that cannot replay yet is pending with
  a reason: an explicit `PENDING_REPLAY` entry (a known capture/host deviation
  from `docs/tracking/items/`) or an automatic pending on a call the runner does not
  map yet (the prepare/execute entrypoints). Classification
  tests fail if a scenario is neither replayed nor pending, so the set is
  always explicit — and the conformance suite
  replays every explicit entry and requires it to still fail, so an entry
  cannot outlive the fix that made its scenario green.
- The harness CLI runs it with `--replay`; the SDK conformance suite runs it
  against the mock in `test-harness/tests/function_baseline_replay.rs`.

```powershell
cargo run -p flex-odbc-test-harness -- --library --queries --case customer_types `
  --case longvarchar_20kb --sidecar "target\debug\rust-sidecar.exe"
```

When a function is implemented, its scenarios move out of `PENDING_REPLAY`
into the replayed set in the same commit as the implementation. `--replay`,
`--queries`, and `--parameters` together are the golden suite: they run
against the mock in `test-harness/tests`, and unchanged against the Java sample
here. Only the Java sample runs the function-replay wave; its default wave is
`--strict-acceptance`. The Rust and C# samples are reduced starters (ADR 0015):
each runs the lifecycle plus `--queries --case customer_types --case
longvarchar_20kb` and takes no part in the function-replay wave.

The tester workflow is in `.claude/skills/odbc-test-author/SKILL.md`; the
`task-tester` agent follows it.

### Status and comparison

The query cases are driven through the `--queries` tier: it allocates an
environment per case, executes each `query_cases()` SQL, fetches every row,
reads each column with `SQLGetData`, and compares the text rows with
`query-baselines.json`. The parameter cases are driven through `--parameters`:
it allocates an environment per case, connects with `DSN=parameters;`, binds
each fixture value with `SQLBindParameter(SQL_PARAM_INPUT)`, executes with
`SQLExecDirect`, and uses the same fetch/`SQLGetData` loop and row comparison
as `--queries`. Function-level baselines are captured, schema-validated,
and replayed: the connection/environment, `SQLExecDirect`, `SQLFreeStmt`,
`SQLCloseCursor`, `SQLFetch`, `SQLBindCol`, `SQLGetData`, `SQLNumResultCols`,
`SQLDescribeCol`, `SQLColAttribute`, `SQLRowCount`, and free-handle scenarios
replay green today; a bound `SQLFetch` reports each column's indicator and
buffer in column order; the prepare/execute scenarios are pending their entrypoints,
and searched-DML counts await the `OperationResponse` status shape (see Replay
above). `query_cases()` and
`compare_rows()` drive the query tier; `compare_page()` covers raw-`Page`
fixture tests, and the baseline matcher covers function replay.

Comparison conventions:

- numbers (`400` == `400.00`, `0.050` == `0.05`),
- booleans (`true` == `1`, `false` == `0`),
- timestamps compared as exact ISO-8601 UTC text,
- ordered by default, with unordered matching available.

The expected rows come from the capture, not from recomputing the join in test
code; the source CSVs are only the samples' input data.
