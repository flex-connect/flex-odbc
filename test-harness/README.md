# flex-odbc test harness

A reusable conformance harness for flex-odbc sidecar implementations. It drives
the SDK (the linked library or a built `flex_odbc.dll`) through the implemented
ODBC lifecycle against any sidecar command line.

```
cargo run -p flex-odbc-test-harness -- [--library | --dll <path>] [--sidecar <command>]...
```

- `--library` — drive the SDK library linked into the harness.
- `--dll <path>` — load a built driver DLL. Without either flag, the harness uses
  `target/release/flex_odbc.dll` when it exists, else `--library`.
- `--sidecar <command>` — repeat for multiple implementations. If omitted, the
  harness reads newline-separated command lines from
  `FLEX_ODBC_CONFORMANCE_SIDECARS`.

The command is a full `implementation.cmd` line, so quoted paths and runtimes
work:

```
cargo run -p flex-odbc-test-harness -- --dll target\release\flex_odbc.dll `
  --sidecar "dotnet samples\csharp_sample\src\bin\Debug\net10.0\CSharpSidecar.dll" `
  --sidecar "java -jar samples\java_sample\target\java-sidecar.jar"
```

For each command the harness allocates an environment and two connections,
checks the connect/reconnect/disconnect SQLSTATEs, truncation and non-ASCII
handling, `SQLConnect`, free-with-live-children, and that the sidecar exits when
the environment is freed. It reports `PASS`/`FAIL` per sidecar and exits non-zero
if any fail.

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

Execute/fetch is not part of the harness yet; it will grow with the statement
surface.

## Result fixtures

`data/customers.csv` and `data/orders.csv` model two upstream collections and
are the canonical fixture data. A sidecar can fetch `/customers/` and `/orders/`
from a REST API, join them locally, and return a `RowSet`; the harness compares
that result with rows derived from the CSVs. Implementations must not read the
fixtures.

Each expected file under `data/expected/` starts with a metadata line:

```
# query: <the SQL this case runs>
```

followed by a CSV header and the expected rows. The query lives in the data, not
in code.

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

- `expected/country_revenue.csv` — join + group by country:

  ```sql
  select c.country, sum(o.revenue) as revenue
  from customers c
  join orders o on c.customer_id = o.customer_id
  group by c.country
  order by c.country
  ```

- `expected/customers.csv` — every typed customer column, ordered by
  `customer_id`.
- `expected/orders.csv` — every typed order column, ordered by `order_id`.

`query_cases()` returns all three cases (`country_revenue`, `customer_types`,
`order_types`).

### SQL Server baselines

The expected files are generated from SQL Server through its ODBC driver, not
hand-written. `scripts/sqlserver-baseline.ps1` recreates the `flex_odbc_test`
schema from the source CSVs, loads the rows, runs each `# query:` line, and
rewrites the rows in `data/expected/*.csv` from the result set.

Prerequisites: Docker and a SQL Server ODBC driver (`ODBC Driver 18 for SQL
Server`, `ODBC Driver 17 for SQL Server`, or the legacy `SQL Server` driver; the
script prefers them in that order).

```powershell
# Use an existing running container; read the SA password from its environment.
.\scripts\sqlserver-baseline.ps1 -ContainerName sql_server_dev

# Or create/start a container (set the password once).
$env:MSSQL_SA_PASSWORD = "<strong password>"
.\scripts\sqlserver-baseline.ps1 -StartContainer
```

The default database is `flex_odbc_test`; `-Server`, `-Database`, and `-Driver`
override the connection. `-ContainerName` selects the Docker container used to
find the SA password (and to start it, with `-StartContainer`); the container
listens on `localhost,1433`.

To add a case, create `data/expected/<case>.csv` with the query on its first
line:

```
# query: select ... from ...
```

then run the script. It fills in the header and rows from SQL Server; review the
generated file and commit it. Timestamps are stored as UTC wall-clock values
(SQL Server `DATETIME` columns, so both modern and legacy drivers return them
consistently) and written back as `YYYY-MM-DDTHH:MM:SSZ`; decimals keep two
places, doubles use a minimal decimal form, and booleans are `true`/`false`.

This is a local development step, not part of CI: GitHub's Windows runners do
not provide Docker. The checked-in expected files are the baselines CI uses.

The same rule applies to function-level cases. Before adding an expectation for
`SQLSetEnvAttr`, `SQLAllocHandle`, `SQLConnect`/`SQLDisconnect`, diagnostics, or
another entrypoint, run the same call sequence against the SQL Server ODBC
driver and record the return code, SQLSTATE, diagnostic records, and handle
state. Query result sets are generated by the script above; capturing
function-level responses is the next extension of the baseline tooling, and no
function-level expectation should be hand-written before that exists.

### Status and comparison

The fixtures are **not driven against implementations yet**: the harness
currently validates the connection lifecycle, and execute/fetch is pending
(#10). The module is unit-tested now; `query_cases()` and `compare_row_set` are
the prepared validation path.

```rust
use flex_odbc_test_harness::fixtures::{
    compare_row_set, country_revenue_case, country_revenue_rows,
};

let case = country_revenue_case()?;
assert_eq!(country_revenue_rows()?, case.expected);
// Once execute/fetch is implemented and a RowSet is returned:
// compare_row_set(&row_set, &case.expected, true)?;
```

Comparison conventions:

- numbers (`400` == `400.00`, `0.050` == `0.05`),
- booleans (`true` == `1`, `false` == `0`),
- timestamps compared as exact ISO-8601 UTC text,
- ordered by default, with unordered matching available.

`country_revenue_rows()` computes the join from the source CSVs; the tests
assert it matches `expected/country_revenue.csv`.
